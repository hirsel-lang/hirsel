use std::{hint::black_box, time::Instant};

fn next(state: u64) -> u64 {
    let a = state ^ (state << 13);
    let b = a ^ (a >> 7);
    b ^ (b << 17)
}

fn samples_f32(n: usize, mut state: u64, shift: u32) -> Vec<f32> {
    (0..n)
        .map(|_| {
            state = next(state);
            (((state >> 32) & 255) as u32 + 1 + shift * 512) as f32 / 512.0
        })
        .collect()
}

fn samples_f64(n: usize, mut state: u64, shift: u32) -> Vec<f64> {
    (0..n)
        .map(|_| {
            state = next(state);
            (((state >> 32) & 255) as u32 + 1 + shift * 512) as f64 / 512.0
        })
        .collect()
}

fn samples_i32(n: usize, mut state: u64) -> Vec<i32> {
    (0..n)
        .map(|_| {
            state = next(state);
            ((state >> 32) & 15) as i32
        })
        .collect()
}

fn samples_i64(n: usize, mut state: u64) -> Vec<i64> {
    (0..n)
        .map(|_| {
            state = next(state);
            ((state >> 32) & 15) as i64
        })
        .collect()
}

fn hash_f32(data: &[f32], seed: u64) -> u64 {
    data.iter().fold(seed, |h, &x| {
        let word = if x.is_nan() {
            u64::MAX
        } else {
            (u64::from(x.to_bits()) + 8192) >> 14
        };
        (h ^ word).wrapping_mul(1099511628211)
    })
}

fn hash_f64(data: &[f64], seed: u64) -> u64 {
    data.iter().fold(seed, |h, &x| {
        let word = if x.is_nan() {
            u64::MAX
        } else {
            (u64::from(x.to_bits()) + 33554432) >> 26
        };
        (h ^ word).wrapping_mul(1099511628211)
    })
}

fn hash_i32(data: &[i32], seed: u64) -> u64 {
    data.iter().fold(seed, |h, &x| {
        let word = x as u32 as u64;
        (h ^ word).wrapping_mul(1099511628211)
    })
}

fn hash_i64(data: &[i64], seed: u64) -> u64 {
    data.iter().fold(seed, |h, &x| {
        let word = x as u64;
        (h ^ word).wrapping_mul(1099511628211)
    })
}

fn angle_atan2_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..1000 {
        let x = i as i32 as f64;
        out[i] = x.atan2(a[i]);
    }
}

fn block2_cos_f32_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i].cos();
    out[i + 1] = a[i + 1].cos();
}

fn block2_cos_f32(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 2 {
        block2_cos_f32_at(a, out, block * 2);
    }
}

fn block2_sin_f32_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i].sin();
    out[i + 1] = a[i + 1].sin();
}

fn block2_sin_f32(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 2 {
        block2_sin_f32_at(a, out, block * 2);
    }
}

fn block4_abs_f32_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i].abs();
    out[i + 1] = a[i + 1].abs();
    out[i + 2] = a[i + 2].abs();
    out[i + 3] = a[i + 3].abs();
}

fn block4_abs_f32(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        block4_abs_f32_at(a, out, block * 4);
    }
}

fn block4_acos_f32_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i].acos();
    out[i + 1] = a[i + 1].acos();
    out[i + 2] = a[i + 2].acos();
    out[i + 3] = a[i + 3].acos();
}

fn block4_acos_f32(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        block4_acos_f32_at(a, out, block * 4);
    }
}

fn block4_acosh_f32_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i].acosh();
    out[i + 1] = a[i + 1].acosh();
    out[i + 2] = a[i + 2].acosh();
    out[i + 3] = a[i + 3].acosh();
}

fn block4_acosh_f32(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        block4_acosh_f32_at(a, out, block * 4);
    }
}

fn block4_asin_f32_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i].asin();
    out[i + 1] = a[i + 1].asin();
    out[i + 2] = a[i + 2].asin();
    out[i + 3] = a[i + 3].asin();
}

fn block4_asin_f32(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        block4_asin_f32_at(a, out, block * 4);
    }
}

fn block4_asinh_f32_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i].asinh();
    out[i + 1] = a[i + 1].asinh();
    out[i + 2] = a[i + 2].asinh();
    out[i + 3] = a[i + 3].asinh();
}

fn block4_asinh_f32(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        block4_asinh_f32_at(a, out, block * 4);
    }
}

fn block4_atan2_f32_at(a: &[f32], b: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i].atan2(b[i]);
    out[i + 1] = a[i + 1].atan2(b[i + 1]);
    out[i + 2] = a[i + 2].atan2(b[i + 2]);
    out[i + 3] = a[i + 3].atan2(b[i + 3]);
}

fn block4_atan2_f32(a: &[f32], b: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        block4_atan2_f32_at(a, b, out, block * 4);
    }
}

fn block4_atan_f32_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i].atan();
    out[i + 1] = a[i + 1].atan();
    out[i + 2] = a[i + 2].atan();
    out[i + 3] = a[i + 3].atan();
}

fn block4_atan_f32(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        block4_atan_f32_at(a, out, block * 4);
    }
}

fn block4_atanh_f32_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i].atanh();
    out[i + 1] = a[i + 1].atanh();
    out[i + 2] = a[i + 2].atanh();
    out[i + 3] = a[i + 3].atanh();
}

fn block4_atanh_f32(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        block4_atanh_f32_at(a, out, block * 4);
    }
}

fn block4_ceil_f32_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i].ceil();
    out[i + 1] = a[i + 1].ceil();
    out[i + 2] = a[i + 2].ceil();
    out[i + 3] = a[i + 3].ceil();
}

fn block4_ceil_f32(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        block4_ceil_f32_at(a, out, block * 4);
    }
}

fn block4_cos_f32_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i].cos();
    out[i + 1] = a[i + 1].cos();
    out[i + 2] = a[i + 2].cos();
    out[i + 3] = a[i + 3].cos();
}

fn block4_cos_f32(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        block4_cos_f32_at(a, out, block * 4);
    }
}

fn block4_cosh_f32_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i].cosh();
    out[i + 1] = a[i + 1].cosh();
    out[i + 2] = a[i + 2].cosh();
    out[i + 3] = a[i + 3].cosh();
}

fn block4_cosh_f32(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        block4_cosh_f32_at(a, out, block * 4);
    }
}

fn block4_exp_f32_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i].exp();
    out[i + 1] = a[i + 1].exp();
    out[i + 2] = a[i + 2].exp();
    out[i + 3] = a[i + 3].exp();
}

fn block4_exp_f32(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        block4_exp_f32_at(a, out, block * 4);
    }
}

fn block4_exp_m1_f32_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i].exp_m1();
    out[i + 1] = a[i + 1].exp_m1();
    out[i + 2] = a[i + 2].exp_m1();
    out[i + 3] = a[i + 3].exp_m1();
}

fn block4_exp_m1_f32(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        block4_exp_m1_f32_at(a, out, block * 4);
    }
}

fn block4_floor_f32_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i].floor();
    out[i + 1] = a[i + 1].floor();
    out[i + 2] = a[i + 2].floor();
    out[i + 3] = a[i + 3].floor();
}

fn block4_floor_f32(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        block4_floor_f32_at(a, out, block * 4);
    }
}

fn block4_ln_1p_f32_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i].ln_1p();
    out[i + 1] = a[i + 1].ln_1p();
    out[i + 2] = a[i + 2].ln_1p();
    out[i + 3] = a[i + 3].ln_1p();
}

fn block4_ln_1p_f32(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        block4_ln_1p_f32_at(a, out, block * 4);
    }
}

fn block4_ln_f32_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i].ln();
    out[i + 1] = a[i + 1].ln();
    out[i + 2] = a[i + 2].ln();
    out[i + 3] = a[i + 3].ln();
}

fn block4_ln_f32(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        block4_ln_f32_at(a, out, block * 4);
    }
}

fn block4_logb_f32_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i].abs().log2().floor();
    out[i + 1] = a[i + 1].abs().log2().floor();
    out[i + 2] = a[i + 2].abs().log2().floor();
    out[i + 3] = a[i + 3].abs().log2().floor();
}

fn block4_logb_f32(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        block4_logb_f32_at(a, out, block * 4);
    }
}

fn block4_sin_f32_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i].sin();
    out[i + 1] = a[i + 1].sin();
    out[i + 2] = a[i + 2].sin();
    out[i + 3] = a[i + 3].sin();
}

fn block4_sin_f32(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        block4_sin_f32_at(a, out, block * 4);
    }
}

fn block4_sinh_f32_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i].sinh();
    out[i + 1] = a[i + 1].sinh();
    out[i + 2] = a[i + 2].sinh();
    out[i + 3] = a[i + 3].sinh();
}

fn block4_sinh_f32(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        block4_sinh_f32_at(a, out, block * 4);
    }
}

fn block4_sqrt_f32_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i].sqrt();
    out[i + 1] = a[i + 1].sqrt();
    out[i + 2] = a[i + 2].sqrt();
    out[i + 3] = a[i + 3].sqrt();
}

fn block4_sqrt_f32(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        block4_sqrt_f32_at(a, out, block * 4);
    }
}

fn block4_tan_f32_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i].tan();
    out[i + 1] = a[i + 1].tan();
    out[i + 2] = a[i + 2].tan();
    out[i + 3] = a[i + 3].tan();
}

fn block4_tan_f32(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        block4_tan_f32_at(a, out, block * 4);
    }
}

fn block4_tanh_f32_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i].tanh();
    out[i + 1] = a[i + 1].tanh();
    out[i + 2] = a[i + 2].tanh();
    out[i + 3] = a[i + 3].tanh();
}

fn block4_tanh_f32(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        block4_tanh_f32_at(a, out, block * 4);
    }
}

fn copy_two_i64_at(a: &[i64], out: &mut [i64], i: usize) {
    out[i] = a[i];
    out[i + 1] = a[i + 1];
}

fn copy_two_i64(a: &[i64], out: &mut [i64]) {
    for block in 0..out.len() / 2 {
        copy_two_i64_at(a, out, block * 2);
    }
}

fn fixed_abs_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..1000 {
        out[i] = a[i].abs();
    }
}

fn fixed_abs_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..1000 {
        out[i] = a[i].abs();
    }
}

fn fixed_acos_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..1000 {
        out[i] = a[i].acos();
    }
}

fn fixed_acos_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..1000 {
        out[i] = a[i].acos();
    }
}

fn fixed_acosh_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..1000 {
        out[i] = a[i].acosh();
    }
}

fn fixed_acosh_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..1000 {
        out[i] = a[i].acosh();
    }
}

fn fixed_asin_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..1000 {
        out[i] = a[i].asin();
    }
}

fn fixed_asin_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..1000 {
        out[i] = a[i].asin();
    }
}

fn fixed_asinh_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..1000 {
        out[i] = a[i].asinh();
    }
}

fn fixed_asinh_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..1000 {
        out[i] = a[i].asinh();
    }
}

fn fixed_atan2_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..1000 {
        out[i] = a[i].atan2(a[i]);
    }
}

fn fixed_atan2_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..1000 {
        out[i] = a[i].atan2(a[i]);
    }
}

fn fixed_atan_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..1000 {
        out[i] = a[i].atan();
    }
}

fn fixed_atan_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..1000 {
        out[i] = a[i].atan();
    }
}

fn fixed_atanh_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..1000 {
        out[i] = a[i].atanh();
    }
}

fn fixed_atanh_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..1000 {
        out[i] = a[i].atanh();
    }
}

fn fixed_cbrt_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..1000 {
        out[i] = a[i].cbrt();
    }
}

fn fixed_cbrt_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..1000 {
        out[i] = a[i].cbrt();
    }
}

fn fixed_ceil_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..1000 {
        out[i] = a[i].ceil();
    }
}

fn fixed_ceil_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..1000 {
        out[i] = a[i].ceil();
    }
}

fn fixed_copysign_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..1000 {
        out[i] = a[i].copysign(a[i]);
    }
}

fn fixed_copysign_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..1000 {
        out[i] = a[i].copysign(a[i]);
    }
}

fn fixed_cos_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..1000 {
        out[i] = a[i].cos();
    }
}

fn fixed_cos_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..1000 {
        out[i] = a[i].cos();
    }
}

fn fixed_cosh_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..1000 {
        out[i] = a[i].cosh();
    }
}

fn fixed_cosh_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..1000 {
        out[i] = a[i].cosh();
    }
}

fn fixed_exp10_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..1000 {
        out[i] = 10.0f32.powf(a[i]);
    }
}

fn fixed_exp10_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..1000 {
        out[i] = 10.0f64.powf(a[i]);
    }
}

fn fixed_exp2_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..1000 {
        out[i] = a[i].exp2();
    }
}

fn fixed_exp2_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..1000 {
        out[i] = a[i].exp2();
    }
}

fn fixed_exp_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..1000 {
        out[i] = a[i].exp();
    }
}

fn fixed_exp_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..1000 {
        out[i] = a[i].exp();
    }
}

fn fixed_exp_m1_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..1000 {
        out[i] = a[i].exp_m1();
    }
}

fn fixed_exp_m1_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..1000 {
        out[i] = a[i].exp_m1();
    }
}

fn fixed_fdim_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..1000 {
        out[i] = (a[i] - a[i]).max(0.0);
    }
}

fn fixed_fdim_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..1000 {
        out[i] = (a[i] - a[i]).max(0.0);
    }
}

fn fixed_floor_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..1000 {
        out[i] = a[i].floor();
    }
}

fn fixed_floor_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..1000 {
        out[i] = a[i].floor();
    }
}

fn fixed_fma_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..1000 {
        out[i] = a[i].mul_add(a[i], a[i]);
    }
}

fn fixed_fma_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..1000 {
        out[i] = a[i].mul_add(a[i], a[i]);
    }
}

fn fixed_fmod_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..1000 {
        out[i] = a[i] % a[i];
    }
}

fn fixed_fmod_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..1000 {
        out[i] = a[i] % a[i];
    }
}

fn fixed_hypot_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..1000 {
        out[i] = a[i].hypot(a[i]);
    }
}

fn fixed_hypot_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..1000 {
        out[i] = a[i].hypot(a[i]);
    }
}

fn fixed_ilogb_f32(a: &[f32], out: &mut [i32]) {
    for i in 0..1000 {
        out[i] = a[i].abs().log2().floor() as i32;
    }
}

fn fixed_ilogb_f64(a: &[f64], out: &mut [i32]) {
    for i in 0..1000 {
        out[i] = a[i].abs().log2().floor() as i32;
    }
}

fn fixed_ldexp_f32(a: &[f32], b: &[i32], out: &mut [f32]) {
    for i in 0..1000 {
        out[i] = a[i] * 2.0f32.powi(b[i]);
    }
}

fn fixed_ldexp_f64(a: &[f64], b: &[i32], out: &mut [f64]) {
    for i in 0..1000 {
        out[i] = a[i] * 2.0f64.powi(b[i]);
    }
}

fn fixed_ln_1p_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..1000 {
        out[i] = a[i].ln_1p();
    }
}

fn fixed_ln_1p_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..1000 {
        out[i] = a[i].ln_1p();
    }
}

fn fixed_ln_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..1000 {
        out[i] = a[i].ln();
    }
}

fn fixed_ln_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..1000 {
        out[i] = a[i].ln();
    }
}

fn fixed_log10_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..1000 {
        out[i] = a[i].log10();
    }
}

fn fixed_log10_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..1000 {
        out[i] = a[i].log10();
    }
}

fn fixed_log2_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..1000 {
        out[i] = a[i].log2();
    }
}

fn fixed_log2_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..1000 {
        out[i] = a[i].log2();
    }
}

fn fixed_max_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..1000 {
        out[i] = a[i].max(a[i]);
    }
}

fn fixed_max_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..1000 {
        out[i] = a[i].max(a[i]);
    }
}

fn fixed_min_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..1000 {
        out[i] = a[i].min(a[i]);
    }
}

fn fixed_min_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..1000 {
        out[i] = a[i].min(a[i]);
    }
}

fn fixed_modf_f32(a: &[f32], out: &mut [f32], other: &mut [f32]) {
    for i in 0..1000 {
        (out[i], other[i]) = (a[i].fract(), a[i].trunc());
    }
}

fn fixed_modf_f64(a: &[f64], out: &mut [f64], other: &mut [f64]) {
    for i in 0..1000 {
        (out[i], other[i]) = (a[i].fract(), a[i].trunc());
    }
}

fn fixed_nextafter_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..1000 {
        out[i] = if a[i] < a[i] {
            a[i].next_up()
        } else if a[i] > a[i] {
            a[i].next_down()
        } else {
            a[i]
        };
    }
}

fn fixed_nextafter_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..1000 {
        out[i] = if a[i] < a[i] {
            a[i].next_up()
        } else if a[i] > a[i] {
            a[i].next_down()
        } else {
            a[i]
        };
    }
}

fn fixed_powf_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..1000 {
        out[i] = a[i].powf(a[i]);
    }
}

fn fixed_powf_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..1000 {
        out[i] = a[i].powf(a[i]);
    }
}

fn fixed_round_even_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..1000 {
        out[i] = a[i].round_ties_even();
    }
}

fn fixed_round_even_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..1000 {
        out[i] = a[i].round_ties_even();
    }
}

fn fixed_round_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..1000 {
        out[i] = a[i].round();
    }
}

fn fixed_round_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..1000 {
        out[i] = a[i].round();
    }
}

fn fixed_sin_cos_f32(a: &[f32], out: &mut [f32], other: &mut [f32]) {
    for i in 0..1000 {
        (out[i], other[i]) = a[i].sin_cos();
    }
}

fn fixed_sin_cos_f64(a: &[f64], out: &mut [f64], other: &mut [f64]) {
    for i in 0..1000 {
        (out[i], other[i]) = a[i].sin_cos();
    }
}

fn fixed_sin_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..1000 {
        out[i] = a[i].sin();
    }
}

fn fixed_sin_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..1000 {
        out[i] = a[i].sin();
    }
}

fn fixed_sinh_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..1000 {
        out[i] = a[i].sinh();
    }
}

fn fixed_sinh_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..1000 {
        out[i] = a[i].sinh();
    }
}

fn fixed_sqrt_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..1000 {
        out[i] = a[i].sqrt();
    }
}

fn fixed_sqrt_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..1000 {
        out[i] = a[i].sqrt();
    }
}

fn fixed_tan_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..1000 {
        out[i] = a[i].tan();
    }
}

fn fixed_tan_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..1000 {
        out[i] = a[i].tan();
    }
}

fn fixed_tanh_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..1000 {
        out[i] = a[i].tanh();
    }
}

fn fixed_tanh_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..1000 {
        out[i] = a[i].tanh();
    }
}

fn fixed_trunc_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..1000 {
        out[i] = a[i].trunc();
    }
}

fn fixed_trunc_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..1000 {
        out[i] = a[i].trunc();
    }
}

fn index_acos_f32(out: &mut [f32]) {
    for i in 0..1000 {
        let x = i as i32 as f32;
        out[i] = x.acos();
    }
}

fn index_acos_f64(out: &mut [f64]) {
    for i in 0..1000 {
        let x = i as i32 as f64;
        out[i] = x.acos();
    }
}

fn index_acosh_f32(out: &mut [f32]) {
    for i in 0..1000 {
        let x = i as i32 as f32;
        out[i] = x.acosh();
    }
}

fn index_acosh_f64(out: &mut [f64]) {
    for i in 0..1000 {
        let x = i as i32 as f64;
        out[i] = x.acosh();
    }
}

fn index_asin_f32(out: &mut [f32]) {
    for i in 0..1000 {
        let x = i as i32 as f32;
        out[i] = x.asin();
    }
}

fn index_asin_f64(out: &mut [f64]) {
    for i in 0..1000 {
        let x = i as i32 as f64;
        out[i] = x.asin();
    }
}

fn index_asinh_f32(out: &mut [f32]) {
    for i in 0..1000 {
        let x = i as i32 as f32;
        out[i] = x.asinh();
    }
}

fn index_asinh_f64(out: &mut [f64]) {
    for i in 0..1000 {
        let x = i as i32 as f64;
        out[i] = x.asinh();
    }
}

fn index_atan2_f32(out: &mut [f32]) {
    for i in 0..1000 {
        let x = i as i32 as f32;
        out[i] = x.atan2(x);
    }
}

fn index_atan2_f64(out: &mut [f64]) {
    for i in 0..1000 {
        let x = i as i32 as f64;
        out[i] = x.atan2(x);
    }
}

fn index_atan_f32(out: &mut [f32]) {
    for i in 0..1000 {
        let x = i as i32 as f32;
        out[i] = x.atan();
    }
}

fn index_atan_f64(out: &mut [f64]) {
    for i in 0..1000 {
        let x = i as i32 as f64;
        out[i] = x.atan();
    }
}

fn index_atanh_f32(out: &mut [f32]) {
    for i in 0..1000 {
        let x = i as i32 as f32;
        out[i] = x.atanh();
    }
}

fn index_atanh_f64(out: &mut [f64]) {
    for i in 0..1000 {
        let x = i as i32 as f64;
        out[i] = x.atanh();
    }
}

fn index_cbrt_f32(out: &mut [f32]) {
    for i in 0..1000 {
        let x = i as i32 as f32;
        out[i] = x.cbrt();
    }
}

fn index_cbrt_f64(out: &mut [f64]) {
    for i in 0..1000 {
        let x = i as i32 as f64;
        out[i] = x.cbrt();
    }
}

fn index_cos_f32(out: &mut [f32]) {
    for i in 0..1000 {
        let x = i as i32 as f32;
        out[i] = x.cos();
    }
}

fn index_cos_f64(out: &mut [f64]) {
    for i in 0..1000 {
        let x = i as i32 as f64;
        out[i] = x.cos();
    }
}

fn index_cosh_f32(out: &mut [f32]) {
    for i in 0..1000 {
        let x = i as i32 as f32;
        out[i] = x.cosh();
    }
}

fn index_cosh_f64(out: &mut [f64]) {
    for i in 0..1000 {
        let x = i as i32 as f64;
        out[i] = x.cosh();
    }
}

fn index_exp10_f32(out: &mut [f32]) {
    for i in 0..1000 {
        let x = i as i32 as f32;
        out[i] = 10.0f32.powf(x);
    }
}

fn index_exp10_f64(out: &mut [f64]) {
    for i in 0..1000 {
        let x = i as i32 as f64;
        out[i] = 10.0f64.powf(x);
    }
}

fn index_exp2_f32(out: &mut [f32]) {
    for i in 0..1000 {
        let x = i as i32 as f32;
        out[i] = x.exp2();
    }
}

fn index_exp2_f64(out: &mut [f64]) {
    for i in 0..1000 {
        let x = i as i32 as f64;
        out[i] = x.exp2();
    }
}

fn index_exp_f32(out: &mut [f32]) {
    for i in 0..1000 {
        let x = i as i32 as f32;
        out[i] = x.exp();
    }
}

fn index_exp_f64(out: &mut [f64]) {
    for i in 0..1000 {
        let x = i as i32 as f64;
        out[i] = x.exp();
    }
}

fn index_exp_m1_f32(out: &mut [f32]) {
    for i in 0..1000 {
        let x = i as i32 as f32;
        out[i] = x.exp_m1();
    }
}

fn index_exp_m1_f64(out: &mut [f64]) {
    for i in 0..1000 {
        let x = i as i32 as f64;
        out[i] = x.exp_m1();
    }
}

fn index_ln_1p_f32(out: &mut [f32]) {
    for i in 0..1000 {
        let x = i as i32 as f32;
        out[i] = x.ln_1p();
    }
}

fn index_ln_1p_f64(out: &mut [f64]) {
    for i in 0..1000 {
        let x = i as i32 as f64;
        out[i] = x.ln_1p();
    }
}

fn index_ln_f32(out: &mut [f32]) {
    for i in 0..1000 {
        let x = i as i32 as f32;
        out[i] = x.ln();
    }
}

fn index_ln_f64(out: &mut [f64]) {
    for i in 0..1000 {
        let x = i as i32 as f64;
        out[i] = x.ln();
    }
}

fn index_log10_f32(out: &mut [f32]) {
    for i in 0..1000 {
        let x = i as i32 as f32;
        out[i] = x.log10();
    }
}

fn index_log10_f64(out: &mut [f64]) {
    for i in 0..1000 {
        let x = i as i32 as f64;
        out[i] = x.log10();
    }
}

fn index_log2_f32(out: &mut [f32]) {
    for i in 0..1000 {
        let x = i as i32 as f32;
        out[i] = x.log2();
    }
}

fn index_log2_f64(out: &mut [f64]) {
    for i in 0..1000 {
        let x = i as i32 as f64;
        out[i] = x.log2();
    }
}

fn index_round_f32(out: &mut [f32]) {
    for i in 0..1000 {
        let x = i as i32 as f32;
        out[i] = x.round();
    }
}

fn index_round_f64(out: &mut [f64]) {
    for i in 0..1000 {
        let x = i as i32 as f64;
        out[i] = x.round();
    }
}

fn index_sin_f32(out: &mut [f32]) {
    for i in 0..1000 {
        let x = i as i32 as f32;
        out[i] = x.sin();
    }
}

fn index_sin_f64(out: &mut [f64]) {
    for i in 0..1000 {
        let x = i as i32 as f64;
        out[i] = x.sin();
    }
}

fn index_sinh_f32(out: &mut [f32]) {
    for i in 0..1000 {
        let x = i as i32 as f32;
        out[i] = x.sinh();
    }
}

fn index_sinh_f64(out: &mut [f64]) {
    for i in 0..1000 {
        let x = i as i32 as f64;
        out[i] = x.sinh();
    }
}

fn index_sqrt_f32(out: &mut [f32]) {
    for i in 0..1000 {
        let x = i as i32 as f32;
        out[i] = x.sqrt();
    }
}

fn index_sqrt_f64(out: &mut [f64]) {
    for i in 0..1000 {
        let x = i as i32 as f64;
        out[i] = x.sqrt();
    }
}

fn index_tan_f32(out: &mut [f32]) {
    for i in 0..1000 {
        let x = i as i32 as f32;
        out[i] = x.tan();
    }
}

fn index_tan_f64(out: &mut [f64]) {
    for i in 0..1000 {
        let x = i as i32 as f64;
        out[i] = x.tan();
    }
}

fn index_tanh_f32(out: &mut [f32]) {
    for i in 0..1000 {
        let x = i as i32 as f32;
        out[i] = x.tanh();
    }
}

fn index_tanh_f64(out: &mut [f64]) {
    for i in 0..1000 {
        let x = i as i32 as f64;
        out[i] = x.tanh();
    }
}

fn map_abs_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i].abs();
    }
}

fn map_acos_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i].acos();
    }
}

fn map_acos_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..out.len() {
        out[i] = a[i].acos();
    }
}

fn map_acosh_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i].acosh();
    }
}

fn map_acosh_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..out.len() {
        out[i] = a[i].acosh();
    }
}

fn map_asin_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i].asin();
    }
}

fn map_asin_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..out.len() {
        out[i] = a[i].asin();
    }
}

fn map_asinh_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i].asinh();
    }
}

fn map_asinh_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..out.len() {
        out[i] = a[i].asinh();
    }
}

fn map_atan2_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i].atan2(a[i]);
    }
}

fn map_atan2_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..out.len() {
        out[i] = a[i].atan2(a[i]);
    }
}

fn map_atan_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i].atan();
    }
}

fn map_atan_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..out.len() {
        out[i] = a[i].atan();
    }
}

fn map_atanh_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i].atanh();
    }
}

fn map_atanh_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..out.len() {
        out[i] = a[i].atanh();
    }
}

fn map_cbrt_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i].cbrt();
    }
}

fn map_cbrt_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..out.len() {
        out[i] = a[i].cbrt();
    }
}

fn map_ceil_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i].ceil();
    }
}

fn map_cos_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i].cos();
    }
}

fn map_cos_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..out.len() {
        out[i] = a[i].cos();
    }
}

fn map_cosh_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i].cosh();
    }
}

fn map_cosh_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..out.len() {
        out[i] = a[i].cosh();
    }
}

fn map_exp10_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = 10.0f32.powf(a[i]);
    }
}

fn map_exp10_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..out.len() {
        out[i] = 10.0f64.powf(a[i]);
    }
}

fn map_exp2_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i].exp2();
    }
}

fn map_exp2_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..out.len() {
        out[i] = a[i].exp2();
    }
}

fn map_exp_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i].exp();
    }
}

fn map_exp_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..out.len() {
        out[i] = a[i].exp();
    }
}

fn map_exp_m1_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i].exp_m1();
    }
}

fn map_exp_m1_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..out.len() {
        out[i] = a[i].exp_m1();
    }
}

fn map_floor_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i].floor();
    }
}

fn map_hypot_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i].hypot(a[i]);
    }
}

fn map_hypot_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..out.len() {
        out[i] = a[i].hypot(a[i]);
    }
}

fn map_ln_1p_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i].ln_1p();
    }
}

fn map_ln_1p_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..out.len() {
        out[i] = a[i].ln_1p();
    }
}

fn map_ln_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i].ln();
    }
}

fn map_ln_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..out.len() {
        out[i] = a[i].ln();
    }
}

fn map_log10_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i].log10();
    }
}

fn map_log10_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..out.len() {
        out[i] = a[i].log10();
    }
}

fn map_log2_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i].log2();
    }
}

fn map_log2_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..out.len() {
        out[i] = a[i].log2();
    }
}

fn map_logb_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i].abs().log2().floor();
    }
}

fn map_nextafter_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = if a[i] < a[i] {
            a[i].next_up()
        } else if a[i] > a[i] {
            a[i].next_down()
        } else {
            a[i]
        };
    }
}

fn map_nextafter_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..out.len() {
        out[i] = if a[i] < a[i] {
            a[i].next_up()
        } else if a[i] > a[i] {
            a[i].next_down()
        } else {
            a[i]
        };
    }
}

fn map_powf_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i].powf(a[i]);
    }
}

fn map_powf_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..out.len() {
        out[i] = a[i].powf(a[i]);
    }
}

fn map_remainder_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i] - (a[i] / a[i]).round_ties_even() * a[i];
    }
}

fn map_remainder_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..out.len() {
        out[i] = a[i] - (a[i] / a[i]).round_ties_even() * a[i];
    }
}

fn map_sin_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i].sin();
    }
}

fn map_sin_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..out.len() {
        out[i] = a[i].sin();
    }
}

fn map_sinh_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i].sinh();
    }
}

fn map_sinh_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..out.len() {
        out[i] = a[i].sinh();
    }
}

fn map_sqrt_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i].sqrt();
    }
}

fn map_tan_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i].tan();
    }
}

fn map_tan_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..out.len() {
        out[i] = a[i].tan();
    }
}

fn map_tanh_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i].tanh();
    }
}

fn map_tanh_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..out.len() {
        out[i] = a[i].tanh();
    }
}

fn pair_acos_f32(a: &[f32], b: &[f32], out: &mut [f32]) {
    for i in 0..10000 {
        out[i] = a[i].acos() + b[i].acos();
    }
}

fn pair_acos_f64(a: &[f64], b: &[f64], out: &mut [f64]) {
    for i in 0..10000 {
        out[i] = a[i].acos() + b[i].acos();
    }
}

fn pair_asin_f32(a: &[f32], b: &[f32], out: &mut [f32]) {
    for i in 0..10000 {
        out[i] = a[i].asin() + b[i].asin();
    }
}

fn pair_asin_f64(a: &[f64], b: &[f64], out: &mut [f64]) {
    for i in 0..10000 {
        out[i] = a[i].asin() + b[i].asin();
    }
}

fn pair_atan_f32(a: &[f32], b: &[f32], out: &mut [f32]) {
    for i in 0..10000 {
        out[i] = a[i].atan() + b[i].atan();
    }
}

fn pair_atan_f64(a: &[f64], b: &[f64], out: &mut [f64]) {
    for i in 0..10000 {
        out[i] = a[i].atan() + b[i].atan();
    }
}

fn pair_cbrt_f32(a: &[f32], b: &[f32], out: &mut [f32]) {
    for i in 0..10000 {
        out[i] = a[i].cbrt() + b[i].cbrt();
    }
}

fn pair_cbrt_f64(a: &[f64], b: &[f64], out: &mut [f64]) {
    for i in 0..10000 {
        out[i] = a[i].cbrt() + b[i].cbrt();
    }
}

fn pair_cos_f32(a: &[f32], b: &[f32], out: &mut [f32]) {
    for i in 0..10000 {
        out[i] = a[i].cos() + b[i].cos();
    }
}

fn pair_cos_f64(a: &[f64], b: &[f64], out: &mut [f64]) {
    for i in 0..10000 {
        out[i] = a[i].cos() + b[i].cos();
    }
}

fn pair_exp_f32(a: &[f32], b: &[f32], out: &mut [f32]) {
    for i in 0..10000 {
        out[i] = a[i].exp() + b[i].exp();
    }
}

fn pair_exp_f64(a: &[f64], b: &[f64], out: &mut [f64]) {
    for i in 0..10000 {
        out[i] = a[i].exp() + b[i].exp();
    }
}

fn pair_sin_f32(a: &[f32], b: &[f32], out: &mut [f32]) {
    for i in 0..10000 {
        out[i] = a[i].sin() + b[i].sin();
    }
}

fn pair_sin_f64(a: &[f64], b: &[f64], out: &mut [f64]) {
    for i in 0..10000 {
        out[i] = a[i].sin() + b[i].sin();
    }
}

fn pair_sinh_f32(a: &[f32], b: &[f32], out: &mut [f32]) {
    for i in 0..10000 {
        out[i] = a[i].sinh() + b[i].sinh();
    }
}

fn pair_sinh_f64(a: &[f64], b: &[f64], out: &mut [f64]) {
    for i in 0..10000 {
        out[i] = a[i].sinh() + b[i].sinh();
    }
}

fn power_powf_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..1000 {
        let x = i as i32 as f32;
        out[i] = x.powf(a[i]);
    }
}

fn power_powf_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..1000 {
        let x = i as i32 as f64;
        out[i] = x.powf(a[i]);
    }
}

fn run_f64_to_f64(
    rounds: usize,
    n: usize,
    shift: u32,
    apply: fn(&[f64], &mut [f64]),
) -> (u128, u64) {
    let a = samples_f64(n, 17, shift);
    let mut out = vec![0.0f64; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_f64(&out, 14695981039346656037),
    )
}

fn run_f32_to_f32(
    rounds: usize,
    n: usize,
    shift: u32,
    apply: fn(&[f32], &mut [f32]),
) -> (u128, u64) {
    let a = samples_f32(n, 17, shift);
    let mut out = vec![0.0f32; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_f32(&out, 14695981039346656037),
    )
}

fn run_f32_f32_to_f32(
    rounds: usize,
    n: usize,
    shift: u32,
    apply: fn(&[f32], &[f32], &mut [f32]),
) -> (u128, u64) {
    let a = samples_f32(n, 17, shift);
    let b = samples_f32(n, 18, 0);
    let mut out = vec![0.0f32; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&b), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_f32(&out, 14695981039346656037),
    )
}

fn run_i64_to_i64(
    rounds: usize,
    n: usize,
    _shift: u32,
    apply: fn(&[i64], &mut [i64]),
) -> (u128, u64) {
    let a = samples_i64(n, 17);
    let mut out = vec![0i64; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_i64(&out, 14695981039346656037),
    )
}

fn run_f32_to_i32(
    rounds: usize,
    n: usize,
    shift: u32,
    apply: fn(&[f32], &mut [i32]),
) -> (u128, u64) {
    let a = samples_f32(n, 17, shift);
    let mut out = vec![0i32; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_i32(&out, 14695981039346656037),
    )
}

fn run_f64_to_i32(
    rounds: usize,
    n: usize,
    shift: u32,
    apply: fn(&[f64], &mut [i32]),
) -> (u128, u64) {
    let a = samples_f64(n, 17, shift);
    let mut out = vec![0i32; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_i32(&out, 14695981039346656037),
    )
}

fn run_f32_i32_to_f32(
    rounds: usize,
    n: usize,
    shift: u32,
    apply: fn(&[f32], &[i32], &mut [f32]),
) -> (u128, u64) {
    let a = samples_f32(n, 17, shift);
    let b = samples_i32(n, 18);
    let mut out = vec![0.0f32; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&b), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_f32(&out, 14695981039346656037),
    )
}

fn run_f64_i32_to_f64(
    rounds: usize,
    n: usize,
    shift: u32,
    apply: fn(&[f64], &[i32], &mut [f64]),
) -> (u128, u64) {
    let a = samples_f64(n, 17, shift);
    let b = samples_i32(n, 18);
    let mut out = vec![0.0f64; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&b), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_f64(&out, 14695981039346656037),
    )
}

fn run_f32_to_f32_f32(
    rounds: usize,
    n: usize,
    shift: u32,
    apply: fn(&[f32], &mut [f32], &mut [f32]),
) -> (u128, u64) {
    let a = samples_f32(n, 17, shift);
    let mut out = vec![0.0f32; n];
    let mut other = vec![0.0f32; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out), black_box(&mut other));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_f32(&other, hash_f32(&out, 14695981039346656037)),
    )
}

fn run_f64_to_f64_f64(
    rounds: usize,
    n: usize,
    shift: u32,
    apply: fn(&[f64], &mut [f64], &mut [f64]),
) -> (u128, u64) {
    let a = samples_f64(n, 17, shift);
    let mut out = vec![0.0f64; n];
    let mut other = vec![0.0f64; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out), black_box(&mut other));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_f64(&other, hash_f64(&out, 14695981039346656037)),
    )
}

fn run_index_to_f32(rounds: usize, n: usize, _shift: u32, apply: fn(&mut [f32])) -> (u128, u64) {
    let mut out = vec![0.0f32; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_f32(&out, 14695981039346656037),
    )
}

fn run_index_to_f64(rounds: usize, n: usize, _shift: u32, apply: fn(&mut [f64])) -> (u128, u64) {
    let mut out = vec![0.0f64; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_f64(&out, 14695981039346656037),
    )
}

fn run_f64_f64_to_f64(
    rounds: usize,
    n: usize,
    shift: u32,
    apply: fn(&[f64], &[f64], &mut [f64]),
) -> (u128, u64) {
    let a = samples_f64(n, 17, shift);
    let b = samples_f64(n, 18, 0);
    let mut out = vec![0.0f64; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&b), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_f64(&out, 14695981039346656037),
    )
}

fn bytes_equal1(a: &[u8], b: &[u8], flags: &mut [u8]) {
    for ((x, y), flag) in a.chunks_exact(1).zip(b.chunks_exact(1)).zip(flags) {
        *flag = u8::from(x == y);
    }
}

fn bytes_less1(a: &[u8], b: &[u8], flags: &mut [u8]) {
    for ((x, y), flag) in a.chunks_exact(1).zip(b.chunks_exact(1)).zip(flags) {
        *flag = u8::from(x < y);
    }
}

fn bytes_greater1(a: &[u8], b: &[u8], flags: &mut [u8]) {
    for ((x, y), flag) in a.chunks_exact(1).zip(b.chunks_exact(1)).zip(flags) {
        *flag = u8::from(x > y);
    }
}

fn bytes_equal2(a: &[u8], b: &[u8], flags: &mut [u8]) {
    for ((x, y), flag) in a.chunks_exact(2).zip(b.chunks_exact(2)).zip(flags) {
        *flag = u8::from(x == y);
    }
}

fn bytes_less2(a: &[u8], b: &[u8], flags: &mut [u8]) {
    for ((x, y), flag) in a.chunks_exact(2).zip(b.chunks_exact(2)).zip(flags) {
        *flag = u8::from(x < y);
    }
}

fn bytes_greater2(a: &[u8], b: &[u8], flags: &mut [u8]) {
    for ((x, y), flag) in a.chunks_exact(2).zip(b.chunks_exact(2)).zip(flags) {
        *flag = u8::from(x > y);
    }
}

fn bytes_equal3(a: &[u8], b: &[u8], flags: &mut [u8]) {
    for ((x, y), flag) in a.chunks_exact(3).zip(b.chunks_exact(3)).zip(flags) {
        *flag = u8::from(x == y);
    }
}

fn bytes_less3(a: &[u8], b: &[u8], flags: &mut [u8]) {
    for ((x, y), flag) in a.chunks_exact(3).zip(b.chunks_exact(3)).zip(flags) {
        *flag = u8::from(x < y);
    }
}

fn bytes_greater3(a: &[u8], b: &[u8], flags: &mut [u8]) {
    for ((x, y), flag) in a.chunks_exact(3).zip(b.chunks_exact(3)).zip(flags) {
        *flag = u8::from(x > y);
    }
}

fn bytes_equal4(a: &[u8], b: &[u8], flags: &mut [u8]) {
    for ((x, y), flag) in a.chunks_exact(4).zip(b.chunks_exact(4)).zip(flags) {
        *flag = u8::from(x == y);
    }
}

fn bytes_less4(a: &[u8], b: &[u8], flags: &mut [u8]) {
    for ((x, y), flag) in a.chunks_exact(4).zip(b.chunks_exact(4)).zip(flags) {
        *flag = u8::from(x < y);
    }
}

fn bytes_greater4(a: &[u8], b: &[u8], flags: &mut [u8]) {
    for ((x, y), flag) in a.chunks_exact(4).zip(b.chunks_exact(4)).zip(flags) {
        *flag = u8::from(x > y);
    }
}

fn bytes_equal5(a: &[u8], b: &[u8], flags: &mut [u8]) {
    for ((x, y), flag) in a.chunks_exact(5).zip(b.chunks_exact(5)).zip(flags) {
        *flag = u8::from(x == y);
    }
}

fn bytes_less5(a: &[u8], b: &[u8], flags: &mut [u8]) {
    for ((x, y), flag) in a.chunks_exact(5).zip(b.chunks_exact(5)).zip(flags) {
        *flag = u8::from(x < y);
    }
}

fn bytes_greater5(a: &[u8], b: &[u8], flags: &mut [u8]) {
    for ((x, y), flag) in a.chunks_exact(5).zip(b.chunks_exact(5)).zip(flags) {
        *flag = u8::from(x > y);
    }
}

fn bytes_equal6(a: &[u8], b: &[u8], flags: &mut [u8]) {
    for ((x, y), flag) in a.chunks_exact(6).zip(b.chunks_exact(6)).zip(flags) {
        *flag = u8::from(x == y);
    }
}

fn bytes_less6(a: &[u8], b: &[u8], flags: &mut [u8]) {
    for ((x, y), flag) in a.chunks_exact(6).zip(b.chunks_exact(6)).zip(flags) {
        *flag = u8::from(x < y);
    }
}

fn bytes_greater6(a: &[u8], b: &[u8], flags: &mut [u8]) {
    for ((x, y), flag) in a.chunks_exact(6).zip(b.chunks_exact(6)).zip(flags) {
        *flag = u8::from(x > y);
    }
}

fn bytes_equal7(a: &[u8], b: &[u8], flags: &mut [u8]) {
    for ((x, y), flag) in a.chunks_exact(7).zip(b.chunks_exact(7)).zip(flags) {
        *flag = u8::from(x == y);
    }
}

fn bytes_less7(a: &[u8], b: &[u8], flags: &mut [u8]) {
    for ((x, y), flag) in a.chunks_exact(7).zip(b.chunks_exact(7)).zip(flags) {
        *flag = u8::from(x < y);
    }
}

fn bytes_greater7(a: &[u8], b: &[u8], flags: &mut [u8]) {
    for ((x, y), flag) in a.chunks_exact(7).zip(b.chunks_exact(7)).zip(flags) {
        *flag = u8::from(x > y);
    }
}

fn bytes_equal8(a: &[u8], b: &[u8], flags: &mut [u8]) {
    for ((x, y), flag) in a.chunks_exact(8).zip(b.chunks_exact(8)).zip(flags) {
        *flag = u8::from(x == y);
    }
}

fn bytes_less8(a: &[u8], b: &[u8], flags: &mut [u8]) {
    for ((x, y), flag) in a.chunks_exact(8).zip(b.chunks_exact(8)).zip(flags) {
        *flag = u8::from(x < y);
    }
}

fn bytes_greater8(a: &[u8], b: &[u8], flags: &mut [u8]) {
    for ((x, y), flag) in a.chunks_exact(8).zip(b.chunks_exact(8)).zip(flags) {
        *flag = u8::from(x > y);
    }
}

fn bytes_equal15(a: &[u8], b: &[u8], flags: &mut [u8]) {
    for ((x, y), flag) in a.chunks_exact(15).zip(b.chunks_exact(15)).zip(flags) {
        *flag = u8::from(x == y);
    }
}

fn bytes_less15(a: &[u8], b: &[u8], flags: &mut [u8]) {
    for ((x, y), flag) in a.chunks_exact(15).zip(b.chunks_exact(15)).zip(flags) {
        *flag = u8::from(x < y);
    }
}

fn bytes_greater15(a: &[u8], b: &[u8], flags: &mut [u8]) {
    for ((x, y), flag) in a.chunks_exact(15).zip(b.chunks_exact(15)).zip(flags) {
        *flag = u8::from(x > y);
    }
}

fn bytes_equal16(a: &[u8], b: &[u8], flags: &mut [u8]) {
    for ((x, y), flag) in a.chunks_exact(16).zip(b.chunks_exact(16)).zip(flags) {
        *flag = u8::from(x == y);
    }
}

fn bytes_less16(a: &[u8], b: &[u8], flags: &mut [u8]) {
    for ((x, y), flag) in a.chunks_exact(16).zip(b.chunks_exact(16)).zip(flags) {
        *flag = u8::from(x < y);
    }
}

fn bytes_greater16(a: &[u8], b: &[u8], flags: &mut [u8]) {
    for ((x, y), flag) in a.chunks_exact(16).zip(b.chunks_exact(16)).zip(flags) {
        *flag = u8::from(x > y);
    }
}

fn bytes_equal31(a: &[u8], b: &[u8], flags: &mut [u8]) {
    for ((x, y), flag) in a.chunks_exact(31).zip(b.chunks_exact(31)).zip(flags) {
        *flag = u8::from(x == y);
    }
}

fn bytes_less31(a: &[u8], b: &[u8], flags: &mut [u8]) {
    for ((x, y), flag) in a.chunks_exact(31).zip(b.chunks_exact(31)).zip(flags) {
        *flag = u8::from(x < y);
    }
}

fn bytes_greater31(a: &[u8], b: &[u8], flags: &mut [u8]) {
    for ((x, y), flag) in a.chunks_exact(31).zip(b.chunks_exact(31)).zip(flags) {
        *flag = u8::from(x > y);
    }
}

fn bytes_equal32(a: &[u8], b: &[u8], flags: &mut [u8]) {
    for ((x, y), flag) in a.chunks_exact(32).zip(b.chunks_exact(32)).zip(flags) {
        *flag = u8::from(x == y);
    }
}

fn bytes_less32(a: &[u8], b: &[u8], flags: &mut [u8]) {
    for ((x, y), flag) in a.chunks_exact(32).zip(b.chunks_exact(32)).zip(flags) {
        *flag = u8::from(x < y);
    }
}

fn bytes_greater32(a: &[u8], b: &[u8], flags: &mut [u8]) {
    for ((x, y), flag) in a.chunks_exact(32).zip(b.chunks_exact(32)).zip(flags) {
        *flag = u8::from(x > y);
    }
}

fn bytes_equal63(a: &[u8], b: &[u8], flags: &mut [u8]) {
    for ((x, y), flag) in a.chunks_exact(63).zip(b.chunks_exact(63)).zip(flags) {
        *flag = u8::from(x == y);
    }
}

fn bytes_less63(a: &[u8], b: &[u8], flags: &mut [u8]) {
    for ((x, y), flag) in a.chunks_exact(63).zip(b.chunks_exact(63)).zip(flags) {
        *flag = u8::from(x < y);
    }
}

fn bytes_greater63(a: &[u8], b: &[u8], flags: &mut [u8]) {
    for ((x, y), flag) in a.chunks_exact(63).zip(b.chunks_exact(63)).zip(flags) {
        *flag = u8::from(x > y);
    }
}

fn bytes_equal64(a: &[u8], b: &[u8], flags: &mut [u8]) {
    for ((x, y), flag) in a.chunks_exact(64).zip(b.chunks_exact(64)).zip(flags) {
        *flag = u8::from(x == y);
    }
}

fn bytes_less64(a: &[u8], b: &[u8], flags: &mut [u8]) {
    for ((x, y), flag) in a.chunks_exact(64).zip(b.chunks_exact(64)).zip(flags) {
        *flag = u8::from(x < y);
    }
}

fn bytes_greater64(a: &[u8], b: &[u8], flags: &mut [u8]) {
    for ((x, y), flag) in a.chunks_exact(64).zip(b.chunks_exact(64)).zip(flags) {
        *flag = u8::from(x > y);
    }
}

fn compare_blocks(
    rounds: usize,
    width: usize,
    change: usize,
    apply: fn(&[u8], &[u8], &mut [u8]),
) -> (u128, u64) {
    let count = 4096 / width;
    let size = count * width;
    let mut state = 23u64;
    let mut a: Vec<_> = (0..size)
        .map(|_| {
            state = next(state);
            ((state >> 32) & 127) as u8
        })
        .collect();
    let b = a.clone();
    if change < width {
        for block in a.chunks_exact_mut(width) {
            block[change] = 255;
        }
    }
    let mut flags = vec![0; count];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&b), black_box(&mut flags));
    }
    let ns = start.elapsed().as_nanos();
    let hash = flags.into_iter().fold(14695981039346656037u64, |h, v| {
        (h ^ u64::from(v)).wrapping_mul(1099511628211)
    });
    (ns * 1000 / (rounds * size) as u128, hash)
}

fn find_zero_u8(a: &[u8]) -> usize {
    for i in 0..a.len() {
        if a[i] == 0 {
            return i;
        }
    }
    0
}
fn scan1_u8(rounds: usize, n: usize, stop: usize, find: fn(&[u8]) -> usize) -> (u128, u64) {
    let mut a = vec![1u8; n];

    if stop < n {
        a[stop] = 0;
    }
    let mut total = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        total = total.wrapping_add(find(black_box(&a)) as u64);
    }
    let ns = start.elapsed().as_nanos();
    let visited = n.min(stop + 1);
    (ns * 1000 / (rounds * visited) as u128, total)
}

fn first_mismatch_u8(a: &[u8], b: &[u8]) -> usize {
    for i in 0..a.len() {
        if a[i] != b[i] {
            return i;
        }
    }
    0
}
fn scan2_u8(rounds: usize, n: usize, stop: usize, find: fn(&[u8], &[u8]) -> usize) -> (u128, u64) {
    let mut a = vec![1u8; n];
    let b = vec![1u8; n];
    if stop < n {
        a[stop] = 0;
    }
    let mut total = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        total = total.wrapping_add(find(black_box(&a), black_box(&b)) as u64);
    }
    let ns = start.elapsed().as_nanos();
    let visited = n.min(stop + 1);
    (ns * 1000 / (rounds * visited) as u128, total)
}

fn first_unit_product_u8(a: &[u8], b: &[u8], c: &[u8]) -> usize {
    for i in 0..a.len() {
        if (a[i] + b[i]) * c[i] == 1 {
            return i;
        }
    }
    0
}
fn scan3_u8(
    rounds: usize,
    n: usize,
    stop: usize,
    find: fn(&[u8], &[u8], &[u8]) -> usize,
) -> (u128, u64) {
    let mut a = vec![1u8; n];
    let b = vec![1u8; n];
    let c = vec![1u8; n];
    if stop < n {
        a[stop] = 0;
    }
    let mut total = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        total = total.wrapping_add(find(black_box(&a), black_box(&b), black_box(&c)) as u64);
    }
    let ns = start.elapsed().as_nanos();
    let visited = n.min(stop + 1);
    (ns * 1000 / (rounds * visited) as u128, total)
}

fn find_zero_u16(a: &[u16]) -> usize {
    for i in 0..a.len() {
        if a[i] == 0 {
            return i;
        }
    }
    0
}
fn scan1_u16(rounds: usize, n: usize, stop: usize, find: fn(&[u16]) -> usize) -> (u128, u64) {
    let mut a = vec![1u16; n];

    if stop < n {
        a[stop] = 0;
    }
    let mut total = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        total = total.wrapping_add(find(black_box(&a)) as u64);
    }
    let ns = start.elapsed().as_nanos();
    let visited = n.min(stop + 1);
    (ns * 1000 / (rounds * visited) as u128, total)
}

fn first_mismatch_u16(a: &[u16], b: &[u16]) -> usize {
    for i in 0..a.len() {
        if a[i] != b[i] {
            return i;
        }
    }
    0
}
fn scan2_u16(
    rounds: usize,
    n: usize,
    stop: usize,
    find: fn(&[u16], &[u16]) -> usize,
) -> (u128, u64) {
    let mut a = vec![1u16; n];
    let b = vec![1u16; n];
    if stop < n {
        a[stop] = 0;
    }
    let mut total = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        total = total.wrapping_add(find(black_box(&a), black_box(&b)) as u64);
    }
    let ns = start.elapsed().as_nanos();
    let visited = n.min(stop + 1);
    (ns * 1000 / (rounds * visited) as u128, total)
}

fn first_unit_product_u16(a: &[u16], b: &[u16], c: &[u16]) -> usize {
    for i in 0..a.len() {
        if (a[i] + b[i]) * c[i] == 1 {
            return i;
        }
    }
    0
}
fn scan3_u16(
    rounds: usize,
    n: usize,
    stop: usize,
    find: fn(&[u16], &[u16], &[u16]) -> usize,
) -> (u128, u64) {
    let mut a = vec![1u16; n];
    let b = vec![1u16; n];
    let c = vec![1u16; n];
    if stop < n {
        a[stop] = 0;
    }
    let mut total = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        total = total.wrapping_add(find(black_box(&a), black_box(&b), black_box(&c)) as u64);
    }
    let ns = start.elapsed().as_nanos();
    let visited = n.min(stop + 1);
    (ns * 1000 / (rounds * visited) as u128, total)
}

fn find_zero_u32(a: &[u32]) -> usize {
    for i in 0..a.len() {
        if a[i] == 0 {
            return i;
        }
    }
    0
}
fn scan1_u32(rounds: usize, n: usize, stop: usize, find: fn(&[u32]) -> usize) -> (u128, u64) {
    let mut a = vec![1u32; n];

    if stop < n {
        a[stop] = 0;
    }
    let mut total = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        total = total.wrapping_add(find(black_box(&a)) as u64);
    }
    let ns = start.elapsed().as_nanos();
    let visited = n.min(stop + 1);
    (ns * 1000 / (rounds * visited) as u128, total)
}

fn first_mismatch_u32(a: &[u32], b: &[u32]) -> usize {
    for i in 0..a.len() {
        if a[i] != b[i] {
            return i;
        }
    }
    0
}
fn scan2_u32(
    rounds: usize,
    n: usize,
    stop: usize,
    find: fn(&[u32], &[u32]) -> usize,
) -> (u128, u64) {
    let mut a = vec![1u32; n];
    let b = vec![1u32; n];
    if stop < n {
        a[stop] = 0;
    }
    let mut total = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        total = total.wrapping_add(find(black_box(&a), black_box(&b)) as u64);
    }
    let ns = start.elapsed().as_nanos();
    let visited = n.min(stop + 1);
    (ns * 1000 / (rounds * visited) as u128, total)
}

fn first_unit_product_u32(a: &[u32], b: &[u32], c: &[u32]) -> usize {
    for i in 0..a.len() {
        if (a[i] + b[i]) * c[i] == 1 {
            return i;
        }
    }
    0
}
fn scan3_u32(
    rounds: usize,
    n: usize,
    stop: usize,
    find: fn(&[u32], &[u32], &[u32]) -> usize,
) -> (u128, u64) {
    let mut a = vec![1u32; n];
    let b = vec![1u32; n];
    let c = vec![1u32; n];
    if stop < n {
        a[stop] = 0;
    }
    let mut total = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        total = total.wrapping_add(find(black_box(&a), black_box(&b), black_box(&c)) as u64);
    }
    let ns = start.elapsed().as_nanos();
    let visited = n.min(stop + 1);
    (ns * 1000 / (rounds * visited) as u128, total)
}

fn find_zero_u64(a: &[u64]) -> usize {
    for i in 0..a.len() {
        if a[i] == 0 {
            return i;
        }
    }
    0
}
fn scan1_u64(rounds: usize, n: usize, stop: usize, find: fn(&[u64]) -> usize) -> (u128, u64) {
    let mut a = vec![1u64; n];

    if stop < n {
        a[stop] = 0;
    }
    let mut total = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        total = total.wrapping_add(find(black_box(&a)) as u64);
    }
    let ns = start.elapsed().as_nanos();
    let visited = n.min(stop + 1);
    (ns * 1000 / (rounds * visited) as u128, total)
}

fn first_mismatch_u64(a: &[u64], b: &[u64]) -> usize {
    for i in 0..a.len() {
        if a[i] != b[i] {
            return i;
        }
    }
    0
}
fn scan2_u64(
    rounds: usize,
    n: usize,
    stop: usize,
    find: fn(&[u64], &[u64]) -> usize,
) -> (u128, u64) {
    let mut a = vec![1u64; n];
    let b = vec![1u64; n];
    if stop < n {
        a[stop] = 0;
    }
    let mut total = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        total = total.wrapping_add(find(black_box(&a), black_box(&b)) as u64);
    }
    let ns = start.elapsed().as_nanos();
    let visited = n.min(stop + 1);
    (ns * 1000 / (rounds * visited) as u128, total)
}

fn first_unit_product_u64(a: &[u64], b: &[u64], c: &[u64]) -> usize {
    for i in 0..a.len() {
        if (a[i] + b[i]) * c[i] == 1 {
            return i;
        }
    }
    0
}
fn scan3_u64(
    rounds: usize,
    n: usize,
    stop: usize,
    find: fn(&[u64], &[u64], &[u64]) -> usize,
) -> (u128, u64) {
    let mut a = vec![1u64; n];
    let b = vec![1u64; n];
    let c = vec![1u64; n];
    if stop < n {
        a[stop] = 0;
    }
    let mut total = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        total = total.wrapping_add(find(black_box(&a), black_box(&b), black_box(&c)) as u64);
    }
    let ns = start.elapsed().as_nanos();
    let visited = n.min(stop + 1);
    (ns * 1000 / (rounds * visited) as u128, total)
}

fn xor_disjoint_4(a: &mut [i32], b: &[i32]) {
    for i in 0..4 {
        a[i] = a[i] ^ b[i];
    }
}
fn time_xor_disjoint_4(rounds: usize) -> (u128, u64) {
    let mut a = samples_i32(4, 17);
    let b = samples_i32(4, 18);
    let start = Instant::now();
    for _ in 0..rounds {
        xor_disjoint_4(black_box(&mut a), black_box(&b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 4) as u128,
        hash_i32(&a, 14695981039346656037),
    )
}

fn xor_overlap_4(a: &mut [i32]) {
    for i in 0..4 {
        a[i] = a[i] ^ a[i + 3];
    }
}
fn time_xor_overlap_4(rounds: usize) -> (u128, u64) {
    let mut a = samples_i32(8, 17);
    let start = Instant::now();
    for _ in 0..rounds {
        xor_overlap_4(black_box(&mut a));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 4) as u128,
        hash_i32(&a, 14695981039346656037),
    )
}

fn xor_disjoint_16(a: &mut [i32], b: &[i32]) {
    for i in 0..16 {
        a[i] = a[i] ^ b[i];
    }
}
fn time_xor_disjoint_16(rounds: usize) -> (u128, u64) {
    let mut a = samples_i32(16, 17);
    let b = samples_i32(16, 18);
    let start = Instant::now();
    for _ in 0..rounds {
        xor_disjoint_16(black_box(&mut a), black_box(&b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 16) as u128,
        hash_i32(&a, 14695981039346656037),
    )
}

fn xor_overlap_16(a: &mut [i32]) {
    for i in 0..16 {
        a[i] = a[i] ^ a[i + 3];
    }
}
fn time_xor_overlap_16(rounds: usize) -> (u128, u64) {
    let mut a = samples_i32(32, 17);
    let start = Instant::now();
    for _ in 0..rounds {
        xor_overlap_16(black_box(&mut a));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 16) as u128,
        hash_i32(&a, 14695981039346656037),
    )
}

fn xor_sum_disjoint_4(a: &mut [i32], b: &[i32], c: &[i32]) {
    for i in 0..4 {
        a[i] = a[i] ^ (b[i] + c[i]);
    }
}
fn time_xor_sum_disjoint_4(rounds: usize) -> (u128, u64) {
    let mut a = samples_i32(4, 17);
    let b = samples_i32(4, 18);
    let c = samples_i32(4, 19);
    let start = Instant::now();
    for _ in 0..rounds {
        xor_sum_disjoint_4(black_box(&mut a), black_box(&b), black_box(&c));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 4) as u128,
        hash_i32(&a, 14695981039346656037),
    )
}

fn xor_sum_overlap_4(a: &mut [i32], c: &[i32]) {
    for i in 0..4 {
        a[i] = a[i] ^ (a[i + 3] + c[i]);
    }
}
fn time_xor_sum_overlap_4(rounds: usize) -> (u128, u64) {
    let mut a = samples_i32(8, 17);
    let c = samples_i32(4, 18);
    let start = Instant::now();
    for _ in 0..rounds {
        xor_sum_overlap_4(black_box(&mut a), black_box(&c));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 4) as u128,
        hash_i32(&a, 14695981039346656037),
    )
}

fn xor_sum_disjoint_16(a: &mut [i32], b: &[i32], c: &[i32]) {
    for i in 0..16 {
        a[i] = a[i] ^ (b[i] + c[i]);
    }
}
fn time_xor_sum_disjoint_16(rounds: usize) -> (u128, u64) {
    let mut a = samples_i32(16, 17);
    let b = samples_i32(16, 18);
    let c = samples_i32(16, 19);
    let start = Instant::now();
    for _ in 0..rounds {
        xor_sum_disjoint_16(black_box(&mut a), black_box(&b), black_box(&c));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 16) as u128,
        hash_i32(&a, 14695981039346656037),
    )
}

fn xor_sum_overlap_16(a: &mut [i32], c: &[i32]) {
    for i in 0..16 {
        a[i] = a[i] ^ (a[i + 3] + c[i]);
    }
}
fn time_xor_sum_overlap_16(rounds: usize) -> (u128, u64) {
    let mut a = samples_i32(32, 17);
    let c = samples_i32(16, 18);
    let start = Instant::now();
    for _ in 0..rounds {
        xor_sum_overlap_16(black_box(&mut a), black_box(&c));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 16) as u128,
        hash_i32(&a, 14695981039346656037),
    )
}

fn scaled_add_disjoint_2(a: &mut [f64], b: &[f64]) {
    let gain = b[0];
    for i in 0..2 {
        a[i] = a[i] + gain * b[i];
    }
}
fn time_scaled_add_disjoint_2(rounds: usize) -> (u128, u64) {
    let mut a = samples_f64(2, 17, 0);
    let b = samples_f64(2, 18, 0);
    let start = Instant::now();
    for _ in 0..rounds {
        scaled_add_disjoint_2(black_box(&mut a), black_box(&b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 2) as u128,
        hash_f64(&a, 14695981039346656037),
    )
}

fn self_scaled_add_disjoint_2(a: &mut [f64], b: &[f64]) {
    let gain = a[0];
    for i in 0..2 {
        a[i] = a[i] + gain * b[i];
    }
}
fn time_self_scaled_add_disjoint_2(rounds: usize) -> (u128, u64) {
    let mut a = samples_f64(2, 17, 0);
    let mut b = samples_f64(2, 18, 0);
    b[0] = -2.0;
    let start = Instant::now();
    for _ in 0..rounds {
        self_scaled_add_disjoint_2(black_box(&mut a), black_box(&b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 2) as u128,
        hash_f64(&a, 14695981039346656037),
    )
}

fn scaled_add_disjoint_3(a: &mut [f64], b: &[f64]) {
    let gain = b[0];
    for i in 0..3 {
        a[i] = a[i] + gain * b[i];
    }
}
fn time_scaled_add_disjoint_3(rounds: usize) -> (u128, u64) {
    let mut a = samples_f64(3, 17, 0);
    let b = samples_f64(3, 18, 0);
    let start = Instant::now();
    for _ in 0..rounds {
        scaled_add_disjoint_3(black_box(&mut a), black_box(&b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 3) as u128,
        hash_f64(&a, 14695981039346656037),
    )
}

fn self_scaled_add_disjoint_3(a: &mut [f64], b: &[f64]) {
    let gain = a[0];
    for i in 0..3 {
        a[i] = a[i] + gain * b[i];
    }
}
fn time_self_scaled_add_disjoint_3(rounds: usize) -> (u128, u64) {
    let mut a = samples_f64(3, 17, 0);
    let mut b = samples_f64(3, 18, 0);
    b[0] = -2.0;
    let start = Instant::now();
    for _ in 0..rounds {
        self_scaled_add_disjoint_3(black_box(&mut a), black_box(&b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 3) as u128,
        hash_f64(&a, 14695981039346656037),
    )
}

fn scaled_add_disjoint_4(a: &mut [f64], b: &[f64]) {
    let gain = b[0];
    for i in 0..4 {
        a[i] = a[i] + gain * b[i];
    }
}
fn time_scaled_add_disjoint_4(rounds: usize) -> (u128, u64) {
    let mut a = samples_f64(4, 17, 0);
    let b = samples_f64(4, 18, 0);
    let start = Instant::now();
    for _ in 0..rounds {
        scaled_add_disjoint_4(black_box(&mut a), black_box(&b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 4) as u128,
        hash_f64(&a, 14695981039346656037),
    )
}

fn self_scaled_add_disjoint_4(a: &mut [f64], b: &[f64]) {
    let gain = a[0];
    for i in 0..4 {
        a[i] = a[i] + gain * b[i];
    }
}
fn time_self_scaled_add_disjoint_4(rounds: usize) -> (u128, u64) {
    let mut a = samples_f64(4, 17, 0);
    let mut b = samples_f64(4, 18, 0);
    b[0] = -2.0;
    let start = Instant::now();
    for _ in 0..rounds {
        self_scaled_add_disjoint_4(black_box(&mut a), black_box(&b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 4) as u128,
        hash_f64(&a, 14695981039346656037),
    )
}

fn small_i32(n: usize, mut state: u64) -> Vec<i32> {
    (0..n)
        .map(|_| {
            state = next(state);
            ((state >> 32) & 15) as i32 - 8
        })
        .collect()
}

fn sum_wrap_i32_32(a: &[i32]) -> i32 {
    let mut total: i32 = 0;
    for i in 0..32 {
        let ax = a[i];
        total = total.wrapping_add(ax);
    }
    total
}

fn fold_i32_to_i32(rounds: usize, n: usize, reduce: fn(&[i32]) -> i32) -> (u128, u64) {
    let a = small_i32(n, 37);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let x = reduce(black_box(&a));
        h = h.wrapping_add(x as u32 as u64);
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * n) as u128, h)
}

fn max_from_neg10000000_f32(a: &[f32]) -> f32 {
    let mut total: f32 = -10000000.0;
    for i in 0..a.len() {
        let ax = a[i];
        total = total.max(ax);
    }
    total
}

fn fold_f32_to_f32(rounds: usize, n: usize, reduce: fn(&[f32]) -> f32) -> (u128, u64) {
    let a = samples_f32(n, 37, 0);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let x = reduce(black_box(&a));
        h = h.wrapping_add(x.to_bits() as u64);
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * n) as u128, h)
}

fn min_from_neg10000000_f32(a: &[f32]) -> f32 {
    let mut total: f32 = -10000000.0;
    for i in 0..a.len() {
        let ax = a[i];
        total = total.min(ax);
    }
    total
}

fn max_from_neg1000_f32(a: &[f32]) -> f32 {
    let mut total: f32 = -1000.0;
    for i in 0..a.len() {
        let ax = a[i];
        total = total.max(ax);
    }
    total
}

fn sum_wrap_i32(a: &[i32]) -> i32 {
    let mut total: i32 = 0;
    for i in 0..a.len() {
        let ax = a[i];
        total = total.wrapping_add(ax);
    }
    total
}

fn sum_wrap_i32_4(a: &[i32]) -> i32 {
    let mut total: i32 = 0;
    for i in 0..4 {
        let ax = a[i];
        total = total.wrapping_add(ax);
    }
    total
}

fn small_u8(n: usize, mut state: u64) -> Vec<u8> {
    (0..n)
        .map(|_| {
            state = next(state);
            ((state >> 32) & 15) as u8
        })
        .collect()
}

fn dot_wrapmul_u8_u8_to_i32_1024(a: &[u8], b: &[u8]) -> i32 {
    let mut total: i32 = 0;
    for i in 0..1024 {
        let ax = a[i] as i32;
        let bx = b[i] as i32;
        total = total.wrapping_add(ax.wrapping_mul(bx));
    }
    total
}

fn fold_u8_u8_to_i32(rounds: usize, n: usize, reduce: fn(&[u8], &[u8]) -> i32) -> (u128, u64) {
    let a = small_u8(n, 37);
    let b = small_u8(n, 45);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let x = reduce(black_box(&a), black_box(&b));
        h = h.wrapping_add(x as u32 as u64);
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * n) as u128, h)
}

fn small_i64(n: usize, mut state: u64) -> Vec<i64> {
    (0..n)
        .map(|_| {
            state = next(state);
            ((state >> 32) & 15) as i64 - 8
        })
        .collect()
}

fn sum_wrap_i64(a: &[i64]) -> i64 {
    let mut total: i64 = 0;
    for i in 0..a.len() {
        let ax = a[i];
        total = total.wrapping_add(ax);
    }
    total
}

fn fold_i64_to_i64(rounds: usize, n: usize, reduce: fn(&[i64]) -> i64) -> (u128, u64) {
    let a = small_i64(n, 37);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let x = reduce(black_box(&a));
        h = h.wrapping_add(x as u64);
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * n) as u128, h)
}

fn small_i8(n: usize, mut state: u64) -> Vec<i8> {
    (0..n)
        .map(|_| {
            state = next(state);
            ((state >> 32) & 15) as i8 - 8
        })
        .collect()
}

fn sum_wrap_i8_4092(a: &[i8]) -> i8 {
    let mut total: i8 = 0;
    for i in 0..4092 {
        let ax = a[i];
        total = total.wrapping_add(ax);
    }
    total
}

fn fold_i8_to_i8(rounds: usize, n: usize, reduce: fn(&[i8]) -> i8) -> (u128, u64) {
    let a = small_i8(n, 37);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let x = reduce(black_box(&a));
        h = h.wrapping_add(x as u8 as u64);
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * n) as u128, h)
}

fn small_i16(n: usize, mut state: u64) -> Vec<i16> {
    (0..n)
        .map(|_| {
            state = next(state);
            ((state >> 32) & 15) as i16 - 8
        })
        .collect()
}

fn sum_wrap_i16_4092(a: &[i16]) -> i16 {
    let mut total: i16 = 0;
    for i in 0..4092 {
        let ax = a[i];
        total = total.wrapping_add(ax);
    }
    total
}

fn fold_i16_to_i16(rounds: usize, n: usize, reduce: fn(&[i16]) -> i16) -> (u128, u64) {
    let a = small_i16(n, 37);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let x = reduce(black_box(&a));
        h = h.wrapping_add(x as u16 as u64);
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * n) as u128, h)
}

fn sum_wrap_i32_4092(a: &[i32]) -> i32 {
    let mut total: i32 = 0;
    for i in 0..4092 {
        let ax = a[i];
        total = total.wrapping_add(ax);
    }
    total
}

fn sum_wrap_i64_4092(a: &[i64]) -> i64 {
    let mut total: i64 = 0;
    for i in 0..4092 {
        let ax = a[i];
        total = total.wrapping_add(ax);
    }
    total
}

fn sum_wrap_u8_to_i64(a: &[u8]) -> i64 {
    let mut total: i64 = 0;
    for i in 0..a.len() {
        let ax = a[i] as i64;
        total = total.wrapping_add(ax);
    }
    total
}

fn fold_u8_to_i64(rounds: usize, n: usize, reduce: fn(&[u8]) -> i64) -> (u128, u64) {
    let a = small_u8(n, 37);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let x = reduce(black_box(&a));
        h = h.wrapping_add(x as u64);
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * n) as u128, h)
}

fn sum_wrap_i8_to_i64(a: &[i8]) -> i64 {
    let mut total: i64 = 0;
    for i in 0..a.len() {
        let ax = a[i] as i64;
        total = total.wrapping_add(ax);
    }
    total
}

fn fold_i8_to_i64(rounds: usize, n: usize, reduce: fn(&[i8]) -> i64) -> (u128, u64) {
    let a = small_i8(n, 37);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let x = reduce(black_box(&a));
        h = h.wrapping_add(x as u64);
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * n) as u128, h)
}

fn dot_wrap_i8_i8_to_i64(a: &[i8], b: &[i8]) -> i64 {
    let mut total: i64 = 0;
    for i in 0..a.len() {
        let ax = a[i] as i64;
        let bx = b[i] as i64;
        total = total.wrapping_add(ax * bx);
    }
    total
}

fn fold_i8_i8_to_i64(rounds: usize, n: usize, reduce: fn(&[i8], &[i8]) -> i64) -> (u128, u64) {
    let a = small_i8(n, 37);
    let b = small_i8(n, 45);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let x = reduce(black_box(&a), black_box(&b));
        h = h.wrapping_add(x as u64);
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * n) as u128, h)
}

fn dot_wrap_u8_u8_to_i64(a: &[u8], b: &[u8]) -> i64 {
    let mut total: i64 = 0;
    for i in 0..a.len() {
        let ax = a[i] as i64;
        let bx = b[i] as i64;
        total = total.wrapping_add(ax * bx);
    }
    total
}

fn fold_u8_u8_to_i64(rounds: usize, n: usize, reduce: fn(&[u8], &[u8]) -> i64) -> (u128, u64) {
    let a = small_u8(n, 37);
    let b = small_u8(n, 45);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let x = reduce(black_box(&a), black_box(&b));
        h = h.wrapping_add(x as u64);
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * n) as u128, h)
}

fn sum_wrap_i16_to_i32(a: &[i16]) -> i32 {
    let mut total: i32 = 0;
    for i in 0..a.len() {
        let ax = a[i] as i32;
        total = total.wrapping_add(ax);
    }
    total
}

fn fold_i16_to_i32(rounds: usize, n: usize, reduce: fn(&[i16]) -> i32) -> (u128, u64) {
    let a = small_i16(n, 37);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let x = reduce(black_box(&a));
        h = h.wrapping_add(x as u32 as u64);
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * n) as u128, h)
}

fn small_u16(n: usize, mut state: u64) -> Vec<u16> {
    (0..n)
        .map(|_| {
            state = next(state);
            ((state >> 32) & 15) as u16
        })
        .collect()
}

fn sum_wrap_u16_to_i32(a: &[u16]) -> i32 {
    let mut total: i32 = 0;
    for i in 0..a.len() {
        let ax = a[i] as i32;
        total = total.wrapping_add(ax);
    }
    total
}

fn fold_u16_to_i32(rounds: usize, n: usize, reduce: fn(&[u16]) -> i32) -> (u128, u64) {
    let a = small_u16(n, 37);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let x = reduce(black_box(&a));
        h = h.wrapping_add(x as u32 as u64);
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * n) as u128, h)
}

fn sum_wrap_i8_to_i16(a: &[i8]) -> i16 {
    let mut total: i16 = 0;
    for i in 0..a.len() {
        let ax = a[i] as i16;
        total = total.wrapping_add(ax);
    }
    total
}

fn fold_i8_to_i16(rounds: usize, n: usize, reduce: fn(&[i8]) -> i16) -> (u128, u64) {
    let a = small_i8(n, 37);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let x = reduce(black_box(&a));
        h = h.wrapping_add(x as u16 as u64);
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * n) as u128, h)
}

fn sum_wrap_u8_to_i16(a: &[u8]) -> i16 {
    let mut total: i16 = 0;
    for i in 0..a.len() {
        let ax = a[i] as i16;
        total = total.wrapping_add(ax);
    }
    total
}

fn fold_u8_to_i16(rounds: usize, n: usize, reduce: fn(&[u8]) -> i16) -> (u128, u64) {
    let a = small_u8(n, 37);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let x = reduce(black_box(&a));
        h = h.wrapping_add(x as u16 as u64);
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * n) as u128, h)
}

fn dot_i8_i8_to_i32(a: &[i8], b: &[i8]) -> i32 {
    let mut total: i32 = 0;
    for i in 0..a.len() {
        let ax = a[i] as i32;
        let bx = b[i] as i32;
        total = total + ax * bx;
    }
    total
}

fn fold_i8_i8_to_i32(rounds: usize, n: usize, reduce: fn(&[i8], &[i8]) -> i32) -> (u128, u64) {
    let a = small_i8(n, 37);
    let b = small_i8(n, 45);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let x = reduce(black_box(&a), black_box(&b));
        h = h.wrapping_add(x as u32 as u64);
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * n) as u128, h)
}

fn dot_wrapmul_i8_u8_to_i32_1024(a: &[i8], b: &[u8]) -> i32 {
    let mut total: i32 = 0;
    for i in 0..1024 {
        let ax = a[i] as i32;
        let bx = b[i] as i32;
        total = total.wrapping_add(ax.wrapping_mul(bx));
    }
    total
}

fn fold_i8_u8_to_i32(rounds: usize, n: usize, reduce: fn(&[i8], &[u8]) -> i32) -> (u128, u64) {
    let a = small_i8(n, 37);
    let b = small_u8(n, 45);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let x = reduce(black_box(&a), black_box(&b));
        h = h.wrapping_add(x as u32 as u64);
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * n) as u128, h)
}

fn dot_wrapmul_u8_i8_to_i32_1024(a: &[u8], b: &[i8]) -> i32 {
    let mut total: i32 = 0;
    for i in 0..1024 {
        let ax = a[i] as i32;
        let bx = b[i] as i32;
        total = total.wrapping_add(ax.wrapping_mul(bx));
    }
    total
}

fn fold_u8_i8_to_i32(rounds: usize, n: usize, reduce: fn(&[u8], &[i8]) -> i32) -> (u128, u64) {
    let a = small_u8(n, 37);
    let b = small_i8(n, 45);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let x = reduce(black_box(&a), black_box(&b));
        h = h.wrapping_add(x as u32 as u64);
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * n) as u128, h)
}

fn sum_wrap_u8_to_i64_1024(a: &[u8]) -> i64 {
    let mut total: i64 = 0;
    for i in 0..1024 {
        let ax = a[i] as i64;
        total = total.wrapping_add(ax);
    }
    total
}

fn dot_wrap_i8_i8_to_i64_1024(a: &[i8], b: &[i8]) -> i64 {
    let mut total: i64 = 0;
    for i in 0..1024 {
        let ax = a[i] as i64;
        let bx = b[i] as i64;
        total = total.wrapping_add(ax * bx);
    }
    total
}

fn dot_wrapmul_i8_i8_to_i32(a: &[i8], b: &[i8]) -> i32 {
    let mut total: i32 = 0;
    for i in 0..a.len() {
        let ax = a[i] as i32;
        let bx = b[i] as i32;
        total = total.wrapping_add(ax.wrapping_mul(bx));
    }
    total
}

fn dot_wrapmul_u8_u8_to_i32_1000(a: &[u8], b: &[u8]) -> i32 {
    let mut total: i32 = 0;
    for i in 0..1000 {
        let ax = a[i] as i32;
        let bx = b[i] as i32;
        total = total.wrapping_add(ax.wrapping_mul(bx));
    }
    total
}

fn sum_wrap_u8_to_i32_1025(a: &[u8]) -> i32 {
    let mut total: i32 = 0;
    for i in 0..1025 {
        let ax = a[i] as i32;
        total = total.wrapping_add(ax);
    }
    total
}

fn fold_u8_to_i32(rounds: usize, n: usize, reduce: fn(&[u8]) -> i32) -> (u128, u64) {
    let a = small_u8(n, 37);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let x = reduce(black_box(&a));
        h = h.wrapping_add(x as u32 as u64);
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * n) as u128, h)
}

fn sum_wrap_u8_to_i64_1025(a: &[u8]) -> i64 {
    let mut total: i64 = 0;
    for i in 0..1025 {
        let ax = a[i] as i64;
        total = total.wrapping_add(ax);
    }
    total
}

fn sum_wrap_u16_to_i64_1025(a: &[u16]) -> i64 {
    let mut total: i64 = 0;
    for i in 0..1025 {
        let ax = a[i] as i64;
        total = total.wrapping_add(ax);
    }
    total
}

fn fold_u16_to_i64(rounds: usize, n: usize, reduce: fn(&[u16]) -> i64) -> (u128, u64) {
    let a = small_u16(n, 37);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let x = reduce(black_box(&a));
        h = h.wrapping_add(x as u64);
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * n) as u128, h)
}

fn sum_wrap_i8_to_i32_1025(a: &[i8]) -> i32 {
    let mut total: i32 = 0;
    for i in 0..1025 {
        let ax = a[i] as i32;
        total = total.wrapping_add(ax);
    }
    total
}

fn fold_i8_to_i32(rounds: usize, n: usize, reduce: fn(&[i8]) -> i32) -> (u128, u64) {
    let a = small_i8(n, 37);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let x = reduce(black_box(&a));
        h = h.wrapping_add(x as u32 as u64);
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * n) as u128, h)
}

fn sum_wrap_i32_to_i64(a: &[i32]) -> i64 {
    let mut total: i64 = 0;
    for i in 0..a.len() {
        let ax = a[i] as i64;
        total = total.wrapping_add(ax);
    }
    total
}

fn fold_i32_to_i64(rounds: usize, n: usize, reduce: fn(&[i32]) -> i64) -> (u128, u64) {
    let a = small_i32(n, 37);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let x = reduce(black_box(&a));
        h = h.wrapping_add(x as u64);
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * n) as u128, h)
}

fn sum_f32(a: &[f32]) -> f32 {
    let mut total: f32 = 0.0;
    for i in 0..a.len() {
        let ax = a[i];
        total = total + ax;
    }
    total
}

fn sum_f64(a: &[f64]) -> f64 {
    let mut total: f64 = 0.0;
    for i in 0..a.len() {
        let ax = a[i];
        total = total + ax;
    }
    total
}

fn fold_f64_to_f64(rounds: usize, n: usize, reduce: fn(&[f64]) -> f64) -> (u128, u64) {
    let a = samples_f64(n, 37, 0);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let x = reduce(black_box(&a));
        h = h.wrapping_add(x.to_bits() as u64);
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * n) as u128, h)
}

fn dot_i32_i32(a: &[i32], b: &[i32]) -> i32 {
    let mut total: i32 = 0;
    for i in 0..a.len() {
        let ax = a[i];
        let bx = b[i];
        total = total + ax * bx;
    }
    total
}

fn fold_i32_i32_to_i32(rounds: usize, n: usize, reduce: fn(&[i32], &[i32]) -> i32) -> (u128, u64) {
    let a = small_i32(n, 37);
    let b = small_i32(n, 45);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let x = reduce(black_box(&a), black_box(&b));
        h = h.wrapping_add(x as u32 as u64);
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * n) as u128, h)
}

fn sum_i32(a: &[i32]) -> i32 {
    let mut total: i32 = 0;
    for i in 0..a.len() {
        let ax = a[i];
        total = total + ax;
    }
    total
}

fn sum_wrap_i32_257(a: &[i32]) -> i32 {
    let mut total: i32 = 0;
    for i in 0..257 {
        let ax = a[i];
        total = total.wrapping_add(ax);
    }
    total
}

fn sum_i32_to_i64(a: &[i32]) -> i64 {
    let mut total: i64 = 0;
    for i in 0..a.len() {
        let ax = a[i] as i64;
        total = total + ax;
    }
    total
}

fn sum_i64(a: &[i64]) -> i64 {
    let mut total: i64 = 0;
    for i in 0..a.len() {
        let ax = a[i];
        total = total + ax;
    }
    total
}

fn sum_i16_to_i64(a: &[i16]) -> i64 {
    let mut total: i64 = 0;
    for i in 0..a.len() {
        let ax = a[i] as i64;
        total = total + ax;
    }
    total
}

fn fold_i16_to_i64(rounds: usize, n: usize, reduce: fn(&[i16]) -> i64) -> (u128, u64) {
    let a = small_i16(n, 37);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let x = reduce(black_box(&a));
        h = h.wrapping_add(x as u64);
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * n) as u128, h)
}

fn sum_u8_to_i64(a: &[u8]) -> i64 {
    let mut total: i64 = 0;
    for i in 0..a.len() {
        let ax = a[i] as i64;
        total = total + ax;
    }
    total
}

fn sum_i16_to_i32(a: &[i16]) -> i32 {
    let mut total: i32 = 0;
    for i in 0..a.len() {
        let ax = a[i] as i32;
        total = total + ax;
    }
    total
}

fn sum_u8_to_i32(a: &[u8]) -> i32 {
    let mut total: i32 = 0;
    for i in 0..a.len() {
        let ax = a[i] as i32;
        total = total + ax;
    }
    total
}

fn sum_wrap_i16(a: &[i16]) -> i16 {
    let mut total: i16 = 0;
    for i in 0..a.len() {
        let ax = a[i];
        total = total.wrapping_add(ax);
    }
    total
}

fn sum_wrap_i8(a: &[i8]) -> i8 {
    let mut total: i8 = 0;
    for i in 0..a.len() {
        let ax = a[i];
        total = total.wrapping_add(ax);
    }
    total
}

fn dot_i64_i64(a: &[i64], b: &[i64]) -> i64 {
    let mut total: i64 = 0;
    for i in 0..a.len() {
        let ax = a[i];
        let bx = b[i];
        total = total + ax * bx;
    }
    total
}

fn fold_i64_i64_to_i64(rounds: usize, n: usize, reduce: fn(&[i64], &[i64]) -> i64) -> (u128, u64) {
    let a = small_i64(n, 37);
    let b = small_i64(n, 45);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let x = reduce(black_box(&a), black_box(&b));
        h = h.wrapping_add(x as u64);
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * n) as u128, h)
}

fn dot_i16_i16_to_i32(a: &[i16], b: &[i16]) -> i32 {
    let mut total: i32 = 0;
    for i in 0..a.len() {
        let ax = a[i] as i32;
        let bx = b[i] as i32;
        total = total + ax * bx;
    }
    total
}

fn fold_i16_i16_to_i32(rounds: usize, n: usize, reduce: fn(&[i16], &[i16]) -> i32) -> (u128, u64) {
    let a = small_i16(n, 37);
    let b = small_i16(n, 45);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let x = reduce(black_box(&a), black_box(&b));
        h = h.wrapping_add(x as u32 as u64);
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * n) as u128, h)
}

fn dot_u8_u8_to_i32(a: &[u8], b: &[u8]) -> i32 {
    let mut total: i32 = 0;
    for i in 0..a.len() {
        let ax = a[i] as i32;
        let bx = b[i] as i32;
        total = total + ax * bx;
    }
    total
}

fn dot_wrapmul_i16_i16(a: &[i16], b: &[i16]) -> i16 {
    let mut total: i16 = 0;
    for i in 0..a.len() {
        let ax = a[i];
        let bx = b[i];
        total = total.wrapping_add(ax.wrapping_mul(bx));
    }
    total
}

fn fold_i16_i16_to_i16(rounds: usize, n: usize, reduce: fn(&[i16], &[i16]) -> i16) -> (u128, u64) {
    let a = small_i16(n, 37);
    let b = small_i16(n, 45);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let x = reduce(black_box(&a), black_box(&b));
        h = h.wrapping_add(x as u16 as u64);
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * n) as u128, h)
}

fn dot_wrap_u8_u8_to_i16(a: &[u8], b: &[u8]) -> i16 {
    let mut total: i16 = 0;
    for i in 0..a.len() {
        let ax = a[i] as i16;
        let bx = b[i] as i16;
        total = total.wrapping_add(ax * bx);
    }
    total
}

fn fold_u8_u8_to_i16(rounds: usize, n: usize, reduce: fn(&[u8], &[u8]) -> i16) -> (u128, u64) {
    let a = small_u8(n, 37);
    let b = small_u8(n, 45);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let x = reduce(black_box(&a), black_box(&b));
        h = h.wrapping_add(x as u16 as u64);
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * n) as u128, h)
}

fn dot_wrapmul_i8_i8(a: &[i8], b: &[i8]) -> i8 {
    let mut total: i8 = 0;
    for i in 0..a.len() {
        let ax = a[i];
        let bx = b[i];
        total = total.wrapping_add(ax.wrapping_mul(bx));
    }
    total
}

fn fold_i8_i8_to_i8(rounds: usize, n: usize, reduce: fn(&[i8], &[i8]) -> i8) -> (u128, u64) {
    let a = small_i8(n, 37);
    let b = small_i8(n, 45);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let x = reduce(black_box(&a), black_box(&b));
        h = h.wrapping_add(x as u8 as u64);
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * n) as u128, h)
}

fn dot_wrapmul_i8_i8_to_i32_1024(a: &[i8], b: &[i8]) -> i32 {
    let mut total: i32 = 0;
    for i in 0..1024 {
        let ax = a[i] as i32;
        let bx = b[i] as i32;
        total = total.wrapping_add(ax.wrapping_mul(bx));
    }
    total
}

fn dot_i8_u8_to_i32(a: &[i8], b: &[u8]) -> i32 {
    let mut total: i32 = 0;
    for i in 0..a.len() {
        let ax = a[i] as i32;
        let bx = b[i] as i32;
        total = total + ax * bx;
    }
    total
}

fn sum_wrap_i64_1024(a: &[i64]) -> i64 {
    let mut total: i64 = 0;
    for i in 0..1024 {
        let ax = a[i];
        total = total.wrapping_add(ax);
    }
    total
}

fn min_from_seed_f32(a: &[f32]) -> f32 {
    let mut total: f32 = a[0];
    for i in 0..a.len() {
        let ax = a[i];
        total = total.min(ax);
    }
    total
}

fn max_from_seed_f32(a: &[f32]) -> f32 {
    let mut total: f32 = a[0];
    for i in 0..a.len() {
        let ax = a[i];
        total = total.max(ax);
    }
    total
}

fn min_from_seed_i32(a: &[i32]) -> i32 {
    let mut total: i32 = a[0];
    for i in 0..a.len() {
        let ax = a[i];
        total = total.min(ax);
    }
    total
}

fn max_from_seed_i32(a: &[i32]) -> i32 {
    let mut total: i32 = a[0];
    for i in 0..a.len() {
        let ax = a[i];
        total = total.max(ax);
    }
    total
}

fn small_u32(n: usize, mut state: u64) -> Vec<u32> {
    (0..n)
        .map(|_| {
            state = next(state);
            ((state >> 32) & 15) as u32
        })
        .collect()
}

fn min_from_seed_u32(a: &[u32]) -> u32 {
    let mut total: u32 = a[0];
    for i in 0..a.len() {
        let ax = a[i];
        total = total.min(ax);
    }
    total
}

fn fold_u32_to_u32(rounds: usize, n: usize, reduce: fn(&[u32]) -> u32) -> (u128, u64) {
    let a = small_u32(n, 37);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let x = reduce(black_box(&a));
        h = h.wrapping_add(x as u64);
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * n) as u128, h)
}

fn max_from_seed_u32(a: &[u32]) -> u32 {
    let mut total: u32 = a[0];
    for i in 0..a.len() {
        let ax = a[i];
        total = total.max(ax);
    }
    total
}

fn dot_wrapmul_u8_u8_to_i32(a: &[u8], b: &[u8]) -> i32 {
    let mut total: i32 = 0;
    for i in 0..a.len() {
        let ax = a[i] as i32;
        let bx = b[i] as i32;
        total = total.wrapping_add(ax.wrapping_mul(bx));
    }
    total
}

fn sum_u32_to_i64(a: &[u32]) -> i64 {
    let mut total: i64 = 0;
    for i in 0..a.len() {
        let ax = a[i] as i64;
        total = total + ax;
    }
    total
}

fn fold_u32_to_i64(rounds: usize, n: usize, reduce: fn(&[u32]) -> i64) -> (u128, u64) {
    let a = small_u32(n, 37);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let x = reduce(black_box(&a));
        h = h.wrapping_add(x as u64);
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * n) as u128, h)
}

fn dot_u8_i8_to_i32(a: &[u8], b: &[i8]) -> i32 {
    let mut total: i32 = 0;
    for i in 0..a.len() {
        let ax = a[i] as i32;
        let bx = b[i] as i32;
        total = total + ax * bx;
    }
    total
}

fn dot_i16_i16_to_i64(a: &[i16], b: &[i16]) -> i64 {
    let mut total: i64 = 0;
    for i in 0..a.len() {
        let ax = a[i] as i64;
        let bx = b[i] as i64;
        total = total + ax * bx;
    }
    total
}

fn fold_i16_i16_to_i64(rounds: usize, n: usize, reduce: fn(&[i16], &[i16]) -> i64) -> (u128, u64) {
    let a = small_i16(n, 37);
    let b = small_i16(n, 45);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let x = reduce(black_box(&a), black_box(&b));
        h = h.wrapping_add(x as u64);
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * n) as u128, h)
}

fn dot_wrap_u8_u8_to_i32(a: &[u8], b: &[u8]) -> i32 {
    let mut total: i32 = 0;
    for i in 0..a.len() {
        let ax = a[i] as i32;
        let bx = b[i] as i32;
        total = total.wrapping_add(ax * bx);
    }
    total
}

fn dot_wrap_u16_u16_to_i32(a: &[u16], b: &[u16]) -> i32 {
    let mut total: i32 = 0;
    for i in 0..a.len() {
        let ax = a[i] as i32;
        let bx = b[i] as i32;
        total = total.wrapping_add(ax * bx);
    }
    total
}

fn fold_u16_u16_to_i32(rounds: usize, n: usize, reduce: fn(&[u16], &[u16]) -> i32) -> (u128, u64) {
    let a = small_u16(n, 37);
    let b = small_u16(n, 45);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let x = reduce(black_box(&a), black_box(&b));
        h = h.wrapping_add(x as u32 as u64);
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * n) as u128, h)
}

fn dot_wrap_i16_u16_to_i32(a: &[i16], b: &[u16]) -> i32 {
    let mut total: i32 = 0;
    for i in 0..a.len() {
        let ax = a[i] as i32;
        let bx = b[i] as i32;
        total = total.wrapping_add(ax * bx);
    }
    total
}

fn fold_i16_u16_to_i32(rounds: usize, n: usize, reduce: fn(&[i16], &[u16]) -> i32) -> (u128, u64) {
    let a = small_i16(n, 37);
    let b = small_u16(n, 45);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let x = reduce(black_box(&a), black_box(&b));
        h = h.wrapping_add(x as u32 as u64);
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * n) as u128, h)
}

fn dot_wrap_u16_u16_to_i64(a: &[u16], b: &[u16]) -> i64 {
    let mut total: i64 = 0;
    for i in 0..a.len() {
        let ax = a[i] as i64;
        let bx = b[i] as i64;
        total = total.wrapping_add(ax * bx);
    }
    total
}

fn fold_u16_u16_to_i64(rounds: usize, n: usize, reduce: fn(&[u16], &[u16]) -> i64) -> (u128, u64) {
    let a = small_u16(n, 37);
    let b = small_u16(n, 45);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let x = reduce(black_box(&a), black_box(&b));
        h = h.wrapping_add(x as u64);
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * n) as u128, h)
}

fn dot_i16_i16_to_i32_1024(a: &[i16], b: &[i16]) -> i32 {
    let mut total: i32 = 0;
    for i in 0..1024 {
        let ax = a[i] as i32;
        let bx = b[i] as i32;
        total = total + ax * bx;
    }
    total
}

fn dot_mul_u16_u16_to_i32_1024(a: &[u16], b: &[u16]) -> i32 {
    let mut total: i32 = 0;
    for i in 0..1024 {
        let ax = a[i] as i32;
        let bx = b[i] as i32;
        total = total + ax.wrapping_mul(bx);
    }
    total
}

fn dot_i8_u8_to_i32_1024(a: &[i8], b: &[u8]) -> i32 {
    let mut total: i32 = 0;
    for i in 0..1024 {
        let ax = a[i] as i32;
        let bx = b[i] as i32;
        total = total + ax * bx;
    }
    total
}

fn dot_i8_i8_to_i32_1024(a: &[i8], b: &[i8]) -> i32 {
    let mut total: i32 = 0;
    for i in 0..1024 {
        let ax = a[i] as i32;
        let bx = b[i] as i32;
        total = total + ax * bx;
    }
    total
}

fn dot_i16_u16_to_i32_1024(a: &[i16], b: &[u16]) -> i32 {
    let mut total: i32 = 0;
    for i in 0..1024 {
        let ax = a[i] as i32;
        let bx = b[i] as i32;
        total = total + ax * bx;
    }
    total
}

fn dot_wrapmul_u16_u16_to_i32_1024(a: &[u16], b: &[u16]) -> i32 {
    let mut total: i32 = 0;
    for i in 0..1024 {
        let ax = a[i] as i32;
        let bx = b[i] as i32;
        total = total.wrapping_add(ax.wrapping_mul(bx));
    }
    total
}

fn sum_i32_255(a: &[i32]) -> i32 {
    let mut total: i32 = 0;
    for i in 0..255 {
        let ax = a[i];
        total = total + ax;
    }
    total
}

fn sum_wrap_i8_128(a: &[i8]) -> i8 {
    let mut total: i8 = 0;
    for i in 0..128 {
        let ax = a[i];
        total = total.wrapping_add(ax);
    }
    total
}

fn min_from_990_f32(a: &[f32]) -> f32 {
    let mut total: f32 = 990.0;
    for i in 0..a.len() {
        let ax = a[i];
        total = total.min(ax);
    }
    total
}

fn sum_f32_256(a: &[f32]) -> f32 {
    let mut total: f32 = 0.0;
    for i in 0..256 {
        let ax = a[i];
        total = total + ax;
    }
    total
}

fn sum_f32_200(a: &[f32]) -> f32 {
    let mut total: f32 = 0.0;
    for i in 0..200 {
        let ax = a[i];
        total = total + ax;
    }
    total
}

fn max_from_0_f32_30(a: &[f32]) -> f32 {
    let mut total: f32 = 0.0;
    for i in 0..30 {
        let ax = a[i];
        total = total.max(ax);
    }
    total
}

fn max_from_0_f32_1024(a: &[f32]) -> f32 {
    let mut total: f32 = 0.0;
    for i in 0..1024 {
        let ax = a[i];
        total = total.max(ax);
    }
    total
}

fn min_from_0_f32_1024(a: &[f32]) -> f32 {
    let mut total: f32 = 0.0;
    for i in 0..1024 {
        let ax = a[i];
        total = total.min(ax);
    }
    total
}

fn max_from_seed_i32_1024(a: &[i32]) -> i32 {
    let mut total: i32 = a[0];
    for i in 0..1024 {
        let ax = a[i];
        total = total.max(ax);
    }
    total
}

fn min_from_seed_i32_1024(a: &[i32]) -> i32 {
    let mut total: i32 = a[0];
    for i in 0..1024 {
        let ax = a[i];
        total = total.min(ax);
    }
    total
}

fn max_from_seed_u32_1024(a: &[u32]) -> u32 {
    let mut total: u32 = a[0];
    for i in 0..1024 {
        let ax = a[i];
        total = total.max(ax);
    }
    total
}

fn min_from_seed_u32_1024(a: &[u32]) -> u32 {
    let mut total: u32 = a[0];
    for i in 0..1024 {
        let ax = a[i];
        total = total.min(ax);
    }
    total
}

fn min_from_100_i32_1024(a: &[i32]) -> i32 {
    let mut total: i32 = 100;
    for i in 0..1024 {
        let ax = a[i];
        total = total.min(ax);
    }
    total
}

fn max_from_100_i32_1024(a: &[i32]) -> i32 {
    let mut total: i32 = 100;
    for i in 0..1024 {
        let ax = a[i];
        total = total.max(ax);
    }
    total
}

fn min_from_100_u32_1024(a: &[u32]) -> u32 {
    let mut total: u32 = 100;
    for i in 0..1024 {
        let ax = a[i];
        total = total.min(ax);
    }
    total
}

fn max_from_100_u32_1024(a: &[u32]) -> u32 {
    let mut total: u32 = 100;
    for i in 0..1024 {
        let ax = a[i];
        total = total.max(ax);
    }
    total
}

fn min_from_1000_i32_256(a: &[i32]) -> i32 {
    let mut total: i32 = 1000;
    for i in 0..256 {
        let ax = a[i];
        total = total.min(ax);
    }
    total
}

fn max_from_1000_u32_256(a: &[u32]) -> u32 {
    let mut total: u32 = 1000;
    for i in 0..256 {
        let ax = a[i];
        total = total.max(ax);
    }
    total
}

fn sum_wrap_i32_256(a: &[i32]) -> i32 {
    let mut total: i32 = 0;
    for i in 0..256 {
        let ax = a[i];
        total = total.wrapping_add(ax);
    }
    total
}

fn sum_f32_15(a: &[f32]) -> f32 {
    let mut total: f32 = 0.0;
    for i in 0..15 {
        let ax = a[i];
        total = total + ax;
    }
    total
}

fn hash_i8(data: &[i8], seed: u64) -> u64 {
    data.iter().fold(seed, |h, &x| {
        (h ^ (x as u8 as u64)).wrapping_mul(1099511628211)
    })
}

fn stream_sdiv_i8(a: &[i8], b: &[i8], out: &mut [i8]) {
    for i in 0..out.len() {
        out[i] = a[i] / b[i];
    }
}

fn write_i8_i8_to_i8_nonzero(
    rounds: usize,
    n: usize,
    apply: fn(&[i8], &[i8], &mut [i8]),
) -> (u128, u64) {
    let a = small_i8(n, 37);
    let mut b = small_i8(n, 45);
    let mut out = vec![7i8; n];
    for x in &mut b {
        *x |= 1;
    }
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&b), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_i8(&out, 14695981039346656037),
    )
}

fn stream_wrapping_add_i8(a: &[i8], b: &[i8], out: &mut [i8]) {
    for i in 0..out.len() {
        out[i] = a[i].wrapping_add(b[i]);
    }
}

fn write_i8_i8_to_i8(rounds: usize, n: usize, apply: fn(&[i8], &[i8], &mut [i8])) -> (u128, u64) {
    let a = small_i8(n, 37);
    let b = small_i8(n, 45);
    let mut out = vec![7i8; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&b), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_i8(&out, 14695981039346656037),
    )
}

fn stream_copy_i32(a: &[i32], out: &mut [i32]) {
    for i in 0..out.len() {
        out[i] = a[i];
    }
}

fn write_i32_to_i32(rounds: usize, n: usize, apply: fn(&[i32], &mut [i32])) -> (u128, u64) {
    let a = small_i32(n, 37);
    let mut out = vec![7i32; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_i32(&out, 14695981039346656037),
    )
}

fn stream_copy_i8(a: &[i8], out: &mut [i8]) {
    for i in 0..out.len() {
        out[i] = a[i];
    }
}

fn write_i8_to_i8(rounds: usize, n: usize, apply: fn(&[i8], &mut [i8])) -> (u128, u64) {
    let a = small_i8(n, 37);
    let mut out = vec![7i8; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_i8(&out, 14695981039346656037),
    )
}

fn stream_fill_0_i8_100(out: &mut [i8]) {
    for i in 0..100 {
        out[i] = 0;
    }
}

fn write_i8(rounds: usize, n: usize, apply: fn(&mut [i8])) -> (u128, u64) {
    let mut out = vec![7i8; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_i8(&out, 14695981039346656037),
    )
}

fn stream_iota_i8_7(out: &mut [i8]) {
    for i in 0..7 {
        out[i] = i as i8;
    }
}

fn stream_copy_i8_34(a: &[i8], out: &mut [i8]) {
    for i in 0..34 {
        out[i] = a[i];
    }
}

fn stream_copy_i8_17(a: &[i8], out: &mut [i8]) {
    for i in 0..17 {
        out[i] = a[i];
    }
}

fn stream_copy_i32_20(a: &[i32], out: &mut [i32]) {
    for i in 0..20 {
        out[i] = a[i];
    }
}

fn stream_copy_i64(a: &[i64], out: &mut [i64]) {
    for i in 0..out.len() {
        out[i] = a[i];
    }
}

fn write_i64_to_i64(rounds: usize, n: usize, apply: fn(&[i64], &mut [i64])) -> (u128, u64) {
    let a = small_i64(n, 37);
    let mut out = vec![7i64; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_i64(&out, 14695981039346656037),
    )
}

fn stream_fill_1_i32_1024(out: &mut [i32]) {
    for i in 0..1024 {
        out[i] = 1;
    }
}

fn write_i32(rounds: usize, n: usize, apply: fn(&mut [i32])) -> (u128, u64) {
    let mut out = vec![7i32; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_i32(&out, 14695981039346656037),
    )
}

fn hash_i16(data: &[i16], seed: u64) -> u64 {
    data.iter().fold(seed, |h, &x| {
        (h ^ (x as u16 as u64)).wrapping_mul(1099511628211)
    })
}

fn stream_wrapping_add_i16(a: &[i16], b: &[i16], out: &mut [i16]) {
    for i in 0..out.len() {
        out[i] = a[i].wrapping_add(b[i]);
    }
}

fn write_i16_i16_to_i16(
    rounds: usize,
    n: usize,
    apply: fn(&[i16], &[i16], &mut [i16]),
) -> (u128, u64) {
    let a = small_i16(n, 37);
    let b = small_i16(n, 45);
    let mut out = vec![7i16; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&b), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_i16(&out, 14695981039346656037),
    )
}

fn stream_wrapping_add_i32(a: &[i32], b: &[i32], out: &mut [i32]) {
    for i in 0..out.len() {
        out[i] = a[i].wrapping_add(b[i]);
    }
}

fn write_i32_i32_to_i32(
    rounds: usize,
    n: usize,
    apply: fn(&[i32], &[i32], &mut [i32]),
) -> (u128, u64) {
    let a = small_i32(n, 37);
    let b = small_i32(n, 45);
    let mut out = vec![7i32; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&b), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_i32(&out, 14695981039346656037),
    )
}

fn stream_iota_i64(out: &mut [i64]) {
    for i in 0..out.len() {
        out[i] = i as i64;
    }
}

fn write_i64(rounds: usize, n: usize, apply: fn(&mut [i64])) -> (u128, u64) {
    let mut out = vec![7i64; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_i64(&out, 14695981039346656037),
    )
}

fn stream_iota_i8_10015(out: &mut [i8]) {
    for i in 0..10015 {
        out[i] = i as i8;
    }
}

fn stream_copy_i8_1024(a: &[i8], out: &mut [i8]) {
    for i in 0..1024 {
        out[i] = a[i];
    }
}

fn stream_fmul_3_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..out.len() {
        out[i] = a[i] * 3.0;
    }
}

fn write_f64_to_f64(rounds: usize, n: usize, apply: fn(&[f64], &mut [f64])) -> (u128, u64) {
    let a = samples_f64(n, 37, 0);
    let mut out = vec![0.0f64; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_f64(&out, 14695981039346656037),
    )
}

fn stream_min_f32_4096(a: &[f32], b: &[f32], out: &mut [f32]) {
    for i in 0..4096 {
        out[i] = a[i].min(b[i]);
    }
}

fn write_f32_f32_to_f32(
    rounds: usize,
    n: usize,
    apply: fn(&[f32], &[f32], &mut [f32]),
) -> (u128, u64) {
    let a = samples_f32(n, 37, 0);
    let b = samples_f32(n, 45, 0);
    let mut out = vec![0.0f32; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&b), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_f32(&out, 14695981039346656037),
    )
}

fn stream_max_f32_4096(a: &[f32], b: &[f32], out: &mut [f32]) {
    for i in 0..4096 {
        out[i] = a[i].max(b[i]);
    }
}

fn stream_min_f64_4096(a: &[f64], b: &[f64], out: &mut [f64]) {
    for i in 0..4096 {
        out[i] = a[i].min(b[i]);
    }
}

fn write_f64_f64_to_f64(
    rounds: usize,
    n: usize,
    apply: fn(&[f64], &[f64], &mut [f64]),
) -> (u128, u64) {
    let a = samples_f64(n, 37, 0);
    let b = samples_f64(n, 45, 0);
    let mut out = vec![0.0f64; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&b), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_f64(&out, 14695981039346656037),
    )
}

fn stream_max_f64_4096(a: &[f64], b: &[f64], out: &mut [f64]) {
    for i in 0..4096 {
        out[i] = a[i].max(b[i]);
    }
}

fn stream_broadcast_i32(value: i32, out: &mut [i32]) {
    for i in 0..out.len() {
        out[i] = value;
    }
}

fn write_i32_scalar(rounds: usize, n: usize, apply: fn(i32, &mut [i32])) -> (u128, u64) {
    let mut out = vec![7i32; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(3i32), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_i32(&out, 14695981039346656037),
    )
}

fn stream_wrapping_add_scalar_i16_1024(value: i16, a: &[i16], out: &mut [i16]) {
    for i in 0..1024 {
        out[i] = a[i].wrapping_add(value);
    }
}

fn write_i16_to_i16_scalar(
    rounds: usize,
    n: usize,
    apply: fn(i16, &[i16], &mut [i16]),
) -> (u128, u64) {
    let a = small_i16(n, 37);
    let mut out = vec![7i16; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(3i16), black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_i16(&out, 14695981039346656037),
    )
}

fn stream_wrapping_add_scalar_i32_1024(value: i32, a: &[i32], out: &mut [i32]) {
    for i in 0..1024 {
        out[i] = a[i].wrapping_add(value);
    }
}

fn write_i32_to_i32_scalar(
    rounds: usize,
    n: usize,
    apply: fn(i32, &[i32], &mut [i32]),
) -> (u128, u64) {
    let a = small_i32(n, 37);
    let mut out = vec![7i32; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(3i32), black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_i32(&out, 14695981039346656037),
    )
}

fn stream_add_2_i8(a: &[i8], out: &mut [i8]) {
    for i in 0..out.len() {
        out[i] = a[i] + 2;
    }
}

fn stream_add_1_i32_5(a: &[i32], out: &mut [i32]) {
    for i in 0..5 {
        out[i] = a[i] + 1;
    }
}

fn stream_wrapping_add_1_i32_4(a: &[i32], out: &mut [i32]) {
    for i in 0..4 {
        out[i] = a[i].wrapping_add(1);
    }
}

fn stream_iota_i32_17(out: &mut [i32]) {
    for i in 0..17 {
        out[i] = i as i32;
    }
}

fn stream_add_i8_1024(a: &[i8], b: &[i8], out: &mut [i8]) {
    for i in 0..1024 {
        out[i] = a[i] + b[i];
    }
}

fn stream_add_i32_128(a: &[i32], b: &[i32], out: &mut [i32]) {
    for i in 0..128 {
        out[i] = a[i] + b[i];
    }
}

fn stream_add_42_i32(a: &[i32], out: &mut [i32]) {
    for i in 0..out.len() {
        out[i] = a[i] + 42;
    }
}

fn stream_negate_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = -a[i];
    }
}

fn write_f32_to_f32(rounds: usize, n: usize, apply: fn(&[f32], &mut [f32])) -> (u128, u64) {
    let a = samples_f32(n, 37, 0);
    let mut out = vec![0.0f32; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_f32(&out, 14695981039346656037),
    )
}

fn stream_add_2_i16(a: &[i16], out: &mut [i16]) {
    for i in 0..out.len() {
        out[i] = a[i] + 2;
    }
}

fn write_i16_to_i16(rounds: usize, n: usize, apply: fn(&[i16], &mut [i16])) -> (u128, u64) {
    let a = small_i16(n, 37);
    let mut out = vec![7i16; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_i16(&out, 14695981039346656037),
    )
}

fn stream_fill_1_i8_1024(out: &mut [i8]) {
    for i in 0..1024 {
        out[i] = 1;
    }
}

fn stream_fill_1_i64_1024(out: &mut [i64]) {
    for i in 0..1024 {
        out[i] = 1;
    }
}

fn stream_fill_1_i64(out: &mut [i64]) {
    for i in 0..out.len() {
        out[i] = 1;
    }
}

fn stream_fill_1_i8_1039(out: &mut [i8]) {
    for i in 0..1039 {
        out[i] = 1;
    }
}

fn stream_fill_1_i8(out: &mut [i8]) {
    for i in 0..out.len() {
        out[i] = 1;
    }
}

fn stream_fadd_f32(a: &[f32], b: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i] + b[i];
    }
}

fn stream_wrapping_add_1_i16_5(a: &[i16], out: &mut [i16]) {
    for i in 0..5 {
        out[i] = a[i].wrapping_add(1);
    }
}

fn stream_wrapping_add_1_i8_5(a: &[i8], out: &mut [i8]) {
    for i in 0..5 {
        out[i] = a[i].wrapping_add(1);
    }
}

fn stream_add_1_i64_5(a: &[i64], out: &mut [i64]) {
    for i in 0..5 {
        out[i] = a[i] + 1;
    }
}

fn hash_u8(data: &[u8], seed: u64) -> u64 {
    data.iter()
        .fold(seed, |h, &x| (h ^ (x as u64)).wrapping_mul(1099511628211))
}

fn stream_udiv_u8_3(a: &[u8], b: &[u8], out: &mut [u8]) {
    for i in 0..3 {
        out[i] = a[i] / b[i];
    }
}

fn write_u8_u8_to_u8_nonzero(
    rounds: usize,
    n: usize,
    apply: fn(&[u8], &[u8], &mut [u8]),
) -> (u128, u64) {
    let a = small_u8(n, 37);
    let mut b = small_u8(n, 45);
    let mut out = vec![7u8; n];
    for x in &mut b {
        *x |= 1;
    }
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&b), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_u8(&out, 14695981039346656037),
    )
}

fn stream_add_1_i32_4(a: &[i32], out: &mut [i32]) {
    for i in 0..4 {
        out[i] = a[i] + 1;
    }
}

fn stream_broadcast_i32_1024(value: i32, out: &mut [i32]) {
    for i in 0..1024 {
        out[i] = value;
    }
}

fn stream_fptrunc_f64_to_f32(a: &[f64], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i] as f32;
    }
}

fn write_f64_to_f32(rounds: usize, n: usize, apply: fn(&[f64], &mut [f32])) -> (u128, u64) {
    let a = samples_f64(n, 37, 0);
    let mut out = vec![0.0f32; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_f32(&out, 14695981039346656037),
    )
}

fn stream_sitofp_i8_to_f32(a: &[i8], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i] as f32;
    }
}

fn write_i8_to_f32(rounds: usize, n: usize, apply: fn(&[i8], &mut [f32])) -> (u128, u64) {
    let a = small_i8(n, 37);
    let mut out = vec![0.0f32; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_f32(&out, 14695981039346656037),
    )
}

fn stream_uitofp_u16_to_f32(a: &[u16], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i] as f32;
    }
}

fn write_u16_to_f32(rounds: usize, n: usize, apply: fn(&[u16], &mut [f32])) -> (u128, u64) {
    let a = small_u16(n, 37);
    let mut out = vec![0.0f32; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_f32(&out, 14695981039346656037),
    )
}

fn stream_sext_i8_to_i32(a: &[i8], out: &mut [i32]) {
    for i in 0..out.len() {
        out[i] = a[i] as i32;
    }
}

fn write_i8_to_i32(rounds: usize, n: usize, apply: fn(&[i8], &mut [i32])) -> (u128, u64) {
    let a = small_i8(n, 37);
    let mut out = vec![7i32; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_i32(&out, 14695981039346656037),
    )
}

fn stream_zext_u8_to_i16(a: &[u8], out: &mut [i16]) {
    for i in 0..out.len() {
        out[i] = a[i] as i16;
    }
}

fn write_u8_to_i16(rounds: usize, n: usize, apply: fn(&[u8], &mut [i16])) -> (u128, u64) {
    let a = small_u8(n, 37);
    let mut out = vec![7i16; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_i16(&out, 14695981039346656037),
    )
}

fn stream_trunc_i64_to_i8(a: &[i64], out: &mut [i8]) {
    for i in 0..out.len() {
        out[i] = a[i] as i8;
    }
}

fn write_i64_to_i8(rounds: usize, n: usize, apply: fn(&[i64], &mut [i8])) -> (u128, u64) {
    let a = small_i64(n, 37);
    let mut out = vec![7i8; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_i8(&out, 14695981039346656037),
    )
}

fn stream_wrapping_mul_3_i8(a: &[i8], out: &mut [i8]) {
    for i in 0..out.len() {
        out[i] = a[i].wrapping_mul(3);
    }
}

fn stream_fmul_3_f64_9(a: &[f64], out: &mut [f64]) {
    for i in 0..9 {
        out[i] = a[i] * 3.0;
    }
}

fn stream_mul_i32(a: &[i32], b: &[i32], out: &mut [i32]) {
    for i in 0..out.len() {
        out[i] = a[i] * b[i];
    }
}

fn stream_fmul_f32(a: &[f32], b: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i] * b[i];
    }
}

fn stream_add_i32_256(a: &[i32], b: &[i32], out: &mut [i32]) {
    for i in 0..256 {
        out[i] = a[i] + b[i];
    }
}

fn stream_sext_i16_to_i32_1024(a: &[i16], out: &mut [i32]) {
    for i in 0..1024 {
        out[i] = a[i] as i32;
    }
}

fn write_i16_to_i32(rounds: usize, n: usize, apply: fn(&[i16], &mut [i32])) -> (u128, u64) {
    let a = small_i16(n, 37);
    let mut out = vec![7i32; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_i32(&out, 14695981039346656037),
    )
}

fn stream_add_i32_431(a: &[i32], b: &[i32], out: &mut [i32]) {
    for i in 0..431 {
        out[i] = a[i] + b[i];
    }
}

fn stream_fadd_f32_431(a: &[f32], b: &[f32], out: &mut [f32]) {
    for i in 0..431 {
        out[i] = a[i] + b[i];
    }
}

fn stream_add_i32(a: &[i32], b: &[i32], out: &mut [i32]) {
    for i in 0..out.len() {
        out[i] = a[i] + b[i];
    }
}

fn stream_add_i32_430(a: &[i32], b: &[i32], out: &mut [i32]) {
    for i in 0..430 {
        out[i] = a[i] + b[i];
    }
}

fn stream_add_i64_431(a: &[i64], b: &[i64], out: &mut [i64]) {
    for i in 0..431 {
        out[i] = a[i] + b[i];
    }
}

fn write_i64_i64_to_i64(
    rounds: usize,
    n: usize,
    apply: fn(&[i64], &[i64], &mut [i64]),
) -> (u128, u64) {
    let a = small_i64(n, 37);
    let b = small_i64(n, 45);
    let mut out = vec![7i64; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&b), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_i64(&out, 14695981039346656037),
    )
}

fn stream_fadd_f64_431(a: &[f64], b: &[f64], out: &mut [f64]) {
    for i in 0..431 {
        out[i] = a[i] + b[i];
    }
}

fn stream_wrapping_add_i8_64(a: &[i8], b: &[i8], out: &mut [i8]) {
    for i in 0..64 {
        out[i] = a[i].wrapping_add(b[i]);
    }
}

fn stream_wrapping_add_i16_32(a: &[i16], b: &[i16], out: &mut [i16]) {
    for i in 0..32 {
        out[i] = a[i].wrapping_add(b[i]);
    }
}

fn stream_wrapping_add_i32_16(a: &[i32], b: &[i32], out: &mut [i32]) {
    for i in 0..16 {
        out[i] = a[i].wrapping_add(b[i]);
    }
}

fn stream_wrapping_mul_i16_32(a: &[i16], b: &[i16], out: &mut [i16]) {
    for i in 0..32 {
        out[i] = a[i].wrapping_mul(b[i]);
    }
}

fn stream_fadd_f32_16(a: &[f32], b: &[f32], out: &mut [f32]) {
    for i in 0..16 {
        out[i] = a[i] + b[i];
    }
}

fn stream_fsub_f32_16(a: &[f32], b: &[f32], out: &mut [f32]) {
    for i in 0..16 {
        out[i] = a[i] - b[i];
    }
}

fn stream_fmul_f32_16(a: &[f32], b: &[f32], out: &mut [f32]) {
    for i in 0..16 {
        out[i] = a[i] * b[i];
    }
}

fn stream_fadd_f32_400(a: &[f32], b: &[f32], out: &mut [f32]) {
    for i in 0..400 {
        out[i] = a[i] + b[i];
    }
}

fn stream_fsub_f32_400(a: &[f32], b: &[f32], out: &mut [f32]) {
    for i in 0..400 {
        out[i] = a[i] - b[i];
    }
}

fn stream_fmul_f32_400(a: &[f32], b: &[f32], out: &mut [f32]) {
    for i in 0..400 {
        out[i] = a[i] * b[i];
    }
}

fn stream_copy_f32_400(a: &[f32], out: &mut [f32]) {
    for i in 0..400 {
        out[i] = a[i];
    }
}

fn stream_iota_i32(out: &mut [i32]) {
    for i in 0..out.len() {
        out[i] = i as i32;
    }
}

fn stream_broadcast_i64_1024(value: i64, out: &mut [i64]) {
    for i in 0..1024 {
        out[i] = value;
    }
}

fn write_i64_scalar(rounds: usize, n: usize, apply: fn(i64, &mut [i64])) -> (u128, u64) {
    let mut out = vec![7i64; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(3i64), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_i64(&out, 14695981039346656037),
    )
}

fn stream_broadcast_i64_1025(value: i64, out: &mut [i64]) {
    for i in 0..1025 {
        out[i] = value;
    }
}

fn stream_and_1_i8_100(a: &[i8], out: &mut [i8]) {
    for i in 0..100 {
        out[i] = a[i] & 1;
    }
}

fn stream_or_1_i8_100(a: &[i8], out: &mut [i8]) {
    for i in 0..100 {
        out[i] = a[i] | 1;
    }
}

fn stream_xor_1_i8_100(a: &[i8], out: &mut [i8]) {
    for i in 0..100 {
        out[i] = a[i] ^ 1;
    }
}

fn stream_wrapping_add_1_i8_100(a: &[i8], out: &mut [i8]) {
    for i in 0..100 {
        out[i] = a[i].wrapping_add(1);
    }
}

fn stream_wrapping_sub_1_i8_100(a: &[i8], out: &mut [i8]) {
    for i in 0..100 {
        out[i] = a[i].wrapping_sub(1);
    }
}

fn stream_wrapping_mul_3_i8_100(a: &[i8], out: &mut [i8]) {
    for i in 0..100 {
        out[i] = a[i].wrapping_mul(3);
    }
}

fn stream_sdiv_3_i8_100(a: &[i8], out: &mut [i8]) {
    for i in 0..100 {
        out[i] = a[i] / 3;
    }
}

fn stream_udiv_3_u8_100(a: &[u8], out: &mut [u8]) {
    for i in 0..100 {
        out[i] = a[i] / 3;
    }
}

fn write_u8_to_u8(rounds: usize, n: usize, apply: fn(&[u8], &mut [u8])) -> (u128, u64) {
    let a = small_u8(n, 37);
    let mut out = vec![7u8; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_u8(&out, 14695981039346656037),
    )
}

fn stream_fadd_3_f32_100(a: &[f32], out: &mut [f32]) {
    for i in 0..100 {
        out[i] = a[i] + 3.0;
    }
}

fn stream_fsub_3_f32_100(a: &[f32], out: &mut [f32]) {
    for i in 0..100 {
        out[i] = a[i] - 3.0;
    }
}

fn stream_fmul_3_f32_100(a: &[f32], out: &mut [f32]) {
    for i in 0..100 {
        out[i] = a[i] * 3.0;
    }
}

fn stream_fdiv_3_f32_100(a: &[f32], out: &mut [f32]) {
    for i in 0..100 {
        out[i] = a[i] / 3.0;
    }
}

fn stream_negate_f32_100(a: &[f32], out: &mut [f32]) {
    for i in 0..100 {
        out[i] = -a[i];
    }
}

fn stream_max_i32(a: &[i32], b: &[i32], out: &mut [i32]) {
    for i in 0..out.len() {
        out[i] = a[i].max(b[i]);
    }
}

fn stream_min_i32(a: &[i32], b: &[i32], out: &mut [i32]) {
    for i in 0..out.len() {
        out[i] = a[i].min(b[i]);
    }
}

fn hash_u32(data: &[u32], seed: u64) -> u64 {
    data.iter()
        .fold(seed, |h, &x| (h ^ (x as u64)).wrapping_mul(1099511628211))
}

fn stream_max_u32(a: &[u32], b: &[u32], out: &mut [u32]) {
    for i in 0..out.len() {
        out[i] = a[i].max(b[i]);
    }
}

fn write_u32_u32_to_u32(
    rounds: usize,
    n: usize,
    apply: fn(&[u32], &[u32], &mut [u32]),
) -> (u128, u64) {
    let a = small_u32(n, 37);
    let b = small_u32(n, 45);
    let mut out = vec![7u32; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&b), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_u32(&out, 14695981039346656037),
    )
}

fn stream_min_u32(a: &[u32], b: &[u32], out: &mut [u32]) {
    for i in 0..out.len() {
        out[i] = a[i].min(b[i]);
    }
}

fn stream_sext_i32_to_i64(a: &[i32], out: &mut [i64]) {
    for i in 0..out.len() {
        out[i] = a[i] as i64;
    }
}

fn write_i32_to_i64(rounds: usize, n: usize, apply: fn(&[i32], &mut [i64])) -> (u128, u64) {
    let a = small_i32(n, 37);
    let mut out = vec![7i64; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_i64(&out, 14695981039346656037),
    )
}

fn stream_zext_u32_to_i64(a: &[u32], out: &mut [i64]) {
    for i in 0..out.len() {
        out[i] = a[i] as i64;
    }
}

fn write_u32_to_i64(rounds: usize, n: usize, apply: fn(&[u32], &mut [i64])) -> (u128, u64) {
    let a = small_u32(n, 37);
    let mut out = vec![7i64; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_i64(&out, 14695981039346656037),
    )
}

fn stream_trunc_i64_to_i32(a: &[i64], out: &mut [i32]) {
    for i in 0..out.len() {
        out[i] = a[i] as i32;
    }
}

fn write_i64_to_i32(rounds: usize, n: usize, apply: fn(&[i64], &mut [i32])) -> (u128, u64) {
    let a = small_i64(n, 37);
    let mut out = vec![7i32; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_i32(&out, 14695981039346656037),
    )
}

fn stream_fpext_f32_to_f64(a: &[f32], out: &mut [f64]) {
    for i in 0..out.len() {
        out[i] = a[i] as f64;
    }
}

fn write_f32_to_f64(rounds: usize, n: usize, apply: fn(&[f32], &mut [f64])) -> (u128, u64) {
    let a = samples_f32(n, 37, 0);
    let mut out = vec![0.0f64; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_f64(&out, 14695981039346656037),
    )
}

fn stream_sitofp_i32_to_f32(a: &[i32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i] as f32;
    }
}

fn write_i32_to_f32(rounds: usize, n: usize, apply: fn(&[i32], &mut [f32])) -> (u128, u64) {
    let a = small_i32(n, 37);
    let mut out = vec![0.0f32; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_f32(&out, 14695981039346656037),
    )
}

fn stream_uitofp_u32_to_f32(a: &[u32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i] as f32;
    }
}

fn write_u32_to_f32(rounds: usize, n: usize, apply: fn(&[u32], &mut [f32])) -> (u128, u64) {
    let a = small_u32(n, 37);
    let mut out = vec![0.0f32; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_f32(&out, 14695981039346656037),
    )
}

fn stream_sdiv_i64_1024(a: &[i64], b: &[i64], out: &mut [i64]) {
    for i in 0..1024 {
        out[i] = a[i] / b[i];
    }
}

fn write_i64_i64_to_i64_nonzero(
    rounds: usize,
    n: usize,
    apply: fn(&[i64], &[i64], &mut [i64]),
) -> (u128, u64) {
    let a = small_i64(n, 37);
    let mut b = small_i64(n, 45);
    let mut out = vec![7i64; n];
    for x in &mut b {
        *x |= 1;
    }
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&b), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_i64(&out, 14695981039346656037),
    )
}

fn stream_sdiv_scalar_i64_1024(value: i64, a: &[i64], out: &mut [i64]) {
    for i in 0..1024 {
        out[i] = a[i] / value;
    }
}

fn write_i64_to_i64_scalar(
    rounds: usize,
    n: usize,
    apply: fn(i64, &[i64], &mut [i64]),
) -> (u128, u64) {
    let a = small_i64(n, 37);
    let mut out = vec![7i64; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(3i64), black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_i64(&out, 14695981039346656037),
    )
}

fn stream_sdiv_neg1_i64_1024(a: &[i64], out: &mut [i64]) {
    for i in 0..1024 {
        out[i] = a[i] / -1;
    }
}

fn stream_sdiv_3_i64_1024(a: &[i64], out: &mut [i64]) {
    for i in 0..1024 {
        out[i] = a[i] / 3;
    }
}

fn small_u64(n: usize, mut state: u64) -> Vec<u64> {
    (0..n)
        .map(|_| {
            state = next(state);
            ((state >> 32) & 15) as u64
        })
        .collect()
}

fn hash_u64(data: &[u64], seed: u64) -> u64 {
    data.iter()
        .fold(seed, |h, &x| (h ^ (x as u64)).wrapping_mul(1099511628211))
}

fn stream_udiv_u64_1024(a: &[u64], b: &[u64], out: &mut [u64]) {
    for i in 0..1024 {
        out[i] = a[i] / b[i];
    }
}

fn write_u64_u64_to_u64_nonzero(
    rounds: usize,
    n: usize,
    apply: fn(&[u64], &[u64], &mut [u64]),
) -> (u128, u64) {
    let a = small_u64(n, 37);
    let mut b = small_u64(n, 45);
    let mut out = vec![7u64; n];
    for x in &mut b {
        *x |= 1;
    }
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&b), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_u64(&out, 14695981039346656037),
    )
}

fn stream_fill_0_i64_3(out: &mut [i64]) {
    for i in 0..3 {
        out[i] = 0;
    }
}

fn stream_mul_3_i32(a: &[i32], out: &mut [i32]) {
    for i in 0..out.len() {
        out[i] = a[i] * 3;
    }
}

fn stream_fill_1_i32_7(out: &mut [i32]) {
    for i in 0..7 {
        out[i] = 1;
    }
}

fn stream_wrapping_add_1_i32_1024(a: &[i32], out: &mut [i32]) {
    for i in 0..1024 {
        out[i] = a[i].wrapping_add(1);
    }
}

fn stream_wrapping_add_i32_1024(a: &[i32], b: &[i32], out: &mut [i32]) {
    for i in 0..1024 {
        out[i] = a[i].wrapping_add(b[i]);
    }
}

fn stream_wrapping_add_1_i32_16(a: &[i32], out: &mut [i32]) {
    for i in 0..16 {
        out[i] = a[i].wrapping_add(1);
    }
}

fn stream_fill_0_i8(out: &mut [i8]) {
    for i in 0..out.len() {
        out[i] = 0;
    }
}

fn stream_wrapping_mul_3_i64_7(a: &[i64], out: &mut [i64]) {
    for i in 0..7 {
        out[i] = a[i].wrapping_mul(3);
    }
}

fn stream_iota_i16(out: &mut [i16]) {
    for i in 0..out.len() {
        out[i] = i as i16;
    }
}

fn write_i16(rounds: usize, n: usize, apply: fn(&mut [i16])) -> (u128, u64) {
    let mut out = vec![7i16; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_i16(&out, 14695981039346656037),
    )
}

fn stream_add_42_i64_1000(a: &[i64], out: &mut [i64]) {
    for i in 0..1000 {
        out[i] = a[i] + 42;
    }
}

fn stream_copy_i8_18(a: &[i8], out: &mut [i8]) {
    for i in 0..18 {
        out[i] = a[i];
    }
}

fn stream_copy_i8_19(a: &[i8], out: &mut [i8]) {
    for i in 0..19 {
        out[i] = a[i];
    }
}

fn stream_copy_i8_20(a: &[i8], out: &mut [i8]) {
    for i in 0..20 {
        out[i] = a[i];
    }
}

fn stream_fadd_f64(a: &[f64], b: &[f64], out: &mut [f64]) {
    for i in 0..out.len() {
        out[i] = a[i] + b[i];
    }
}

fn stream_uitofp_u64_to_f64_256(a: &[u64], out: &mut [f64]) {
    for i in 0..256 {
        out[i] = a[i] as f64;
    }
}

fn write_u64_to_f64(rounds: usize, n: usize, apply: fn(&[u64], &mut [f64])) -> (u128, u64) {
    let a = small_u64(n, 37);
    let mut out = vec![0.0f64; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_f64(&out, 14695981039346656037),
    )
}

fn stream_fmul_scalar_f32_256(value: f32, a: &[f32], out: &mut [f32]) {
    for i in 0..256 {
        out[i] = a[i] * value;
    }
}

fn write_f32_to_f32_scalar(
    rounds: usize,
    n: usize,
    apply: fn(f32, &[f32], &mut [f32]),
) -> (u128, u64) {
    let a = samples_f32(n, 37, 0);
    let mut out = vec![0.0f32; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(3.0f32), black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_f32(&out, 14695981039346656037),
    )
}

fn stream_wrapping_add_i8_7(a: &[i8], b: &[i8], out: &mut [i8]) {
    for i in 0..7 {
        out[i] = a[i].wrapping_add(b[i]);
    }
}

fn stream_fill_0_i32(out: &mut [i32]) {
    for i in 0..out.len() {
        out[i] = 0;
    }
}

fn stream_fill_0_i32_1030(out: &mut [i32]) {
    for i in 0..1030 {
        out[i] = 0;
    }
}

fn stream_iota_i32_1024(out: &mut [i32]) {
    for i in 0..1024 {
        out[i] = i as i32;
    }
}

fn stream_iota_i64_19(out: &mut [i64]) {
    for i in 0..19 {
        out[i] = i as i64;
    }
}

fn stream_broadcast_i8(value: i8, out: &mut [i8]) {
    for i in 0..out.len() {
        out[i] = value;
    }
}

fn write_i8_scalar(rounds: usize, n: usize, apply: fn(i8, &mut [i8])) -> (u128, u64) {
    let mut out = vec![7i8; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(3i8), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_i8(&out, 14695981039346656037),
    )
}

fn stream_fill_1_i8_64(out: &mut [i8]) {
    for i in 0..64 {
        out[i] = 1;
    }
}

fn stream_fill_1_i32_16(out: &mut [i32]) {
    for i in 0..16 {
        out[i] = 1;
    }
}

fn stream_fill_1_i32_17(out: &mut [i32]) {
    for i in 0..17 {
        out[i] = 1;
    }
}

fn stream_min_f32(a: &[f32], b: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i].min(b[i]);
    }
}

fn stream_max_f32(a: &[f32], b: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i].max(b[i]);
    }
}

fn stream_fill_42_i32(out: &mut [i32]) {
    for i in 0..out.len() {
        out[i] = 42;
    }
}

fn stream_add_i32_200(a: &[i32], b: &[i32], out: &mut [i32]) {
    for i in 0..200 {
        out[i] = a[i] + b[i];
    }
}

fn stream_fmul_3_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i] * 3.0;
    }
}

fn stream_add_i64_128(a: &[i64], b: &[i64], out: &mut [i64]) {
    for i in 0..128 {
        out[i] = a[i] + b[i];
    }
}

fn stream_fadd_1_f64(a: &[f64], out: &mut [f64]) {
    for i in 0..out.len() {
        out[i] = a[i] + 1.0;
    }
}

fn stream_add_i32_8(a: &[i32], b: &[i32], out: &mut [i32]) {
    for i in 0..8 {
        out[i] = a[i] + b[i];
    }
}

fn stream_sdiv_i64_1025(a: &[i64], b: &[i64], out: &mut [i64]) {
    for i in 0..1025 {
        out[i] = a[i] / b[i];
    }
}

fn stream_sdiv_scalar_i64_1025(value: i64, a: &[i64], out: &mut [i64]) {
    for i in 0..1025 {
        out[i] = a[i] / value;
    }
}

fn stream_sdiv_neg1_i64_1025(a: &[i64], out: &mut [i64]) {
    for i in 0..1025 {
        out[i] = a[i] / -1;
    }
}

fn stream_sdiv_3_i64_1025(a: &[i64], out: &mut [i64]) {
    for i in 0..1025 {
        out[i] = a[i] / 3;
    }
}

fn stream_fill_1_i16_15(out: &mut [i16]) {
    for i in 0..15 {
        out[i] = 1;
    }
}

fn stream_fill_1_i16_255(out: &mut [i16]) {
    for i in 0..255 {
        out[i] = 1;
    }
}

fn stream_fill_1_i16_257(out: &mut [i16]) {
    for i in 0..257 {
        out[i] = 1;
    }
}

fn stream_fill_1_i16_65535(out: &mut [i16]) {
    for i in 0..65535 {
        out[i] = 1;
    }
}

fn stream_fill_1_i16_65537(out: &mut [i16]) {
    for i in 0..65537 {
        out[i] = 1;
    }
}

fn stream_fill_0_i32_15(out: &mut [i32]) {
    for i in 0..15 {
        out[i] = 0;
    }
}

fn stream_iota_i8(out: &mut [i8]) {
    for i in 0..out.len() {
        out[i] = i as i8;
    }
}

fn stream_wrapping_mul_3_i64_3(a: &[i64], out: &mut [i64]) {
    for i in 0..3 {
        out[i] = a[i].wrapping_mul(3);
    }
}

fn lanes2_add_f64_f64_at(a: &[f64], b: &[f64], out: &mut [f64], i: usize) {
    out[i] = a[i] + b[i];
    out[i + 1] = a[i + 1] + b[i + 1];
}

fn lanes2_add_f64_f64(a: &[f64], b: &[f64], out: &mut [f64]) {
    for block in 0..out.len() / 2 {
        lanes2_add_f64_f64_at(a, b, out, block * 2);
    }
}

fn lanes_f64_f64_to_f64(
    rounds: usize,
    n: usize,
    apply: fn(&[f64], &[f64], &mut [f64]),
) -> (u128, u64) {
    let a = samples_f64(n, 37, 0);
    let b = samples_f64(n, 45, 0);
    let mut out = vec![0.0f64; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&b), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_f64(&out, 14695981039346656037),
    )
}

fn lanes2_sub_f64_f64_at(a: &[f64], b: &[f64], out: &mut [f64], i: usize) {
    out[i] = a[i] - b[i];
    out[i + 1] = a[i + 1] - b[i + 1];
}

fn lanes2_sub_f64_f64(a: &[f64], b: &[f64], out: &mut [f64]) {
    for block in 0..out.len() / 2 {
        lanes2_sub_f64_f64_at(a, b, out, block * 2);
    }
}

fn lanes2_mul_f64_f64_at(a: &[f64], b: &[f64], out: &mut [f64], i: usize) {
    out[i] = a[i] * b[i];
    out[i + 1] = a[i + 1] * b[i + 1];
}

fn lanes2_mul_f64_f64(a: &[f64], b: &[f64], out: &mut [f64]) {
    for block in 0..out.len() / 2 {
        lanes2_mul_f64_f64_at(a, b, out, block * 2);
    }
}

fn lanes2_div_f64_f64_at(a: &[f64], b: &[f64], out: &mut [f64], i: usize) {
    out[i] = a[i] / b[i];
    out[i + 1] = a[i + 1] / b[i + 1];
}

fn lanes2_div_f64_f64(a: &[f64], b: &[f64], out: &mut [f64]) {
    for block in 0..out.len() / 2 {
        lanes2_div_f64_f64_at(a, b, out, block * 2);
    }
}

fn lanes4_add_f32_f32_at(a: &[f32], b: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i] + b[i];
    out[i + 1] = a[i + 1] + b[i + 1];
    out[i + 2] = a[i + 2] + b[i + 2];
    out[i + 3] = a[i + 3] + b[i + 3];
}

fn lanes4_add_f32_f32(a: &[f32], b: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        lanes4_add_f32_f32_at(a, b, out, block * 4);
    }
}

fn lanes_f32_f32_to_f32(
    rounds: usize,
    n: usize,
    apply: fn(&[f32], &[f32], &mut [f32]),
) -> (u128, u64) {
    let a = samples_f32(n, 37, 0);
    let b = samples_f32(n, 45, 0);
    let mut out = vec![0.0f32; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&b), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_f32(&out, 14695981039346656037),
    )
}

fn lanes4_sub_f32_f32_at(a: &[f32], b: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i] - b[i];
    out[i + 1] = a[i + 1] - b[i + 1];
    out[i + 2] = a[i + 2] - b[i + 2];
    out[i + 3] = a[i + 3] - b[i + 3];
}

fn lanes4_sub_f32_f32(a: &[f32], b: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        lanes4_sub_f32_f32_at(a, b, out, block * 4);
    }
}

fn lanes4_mul_f32_f32_at(a: &[f32], b: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i] * b[i];
    out[i + 1] = a[i + 1] * b[i + 1];
    out[i + 2] = a[i + 2] * b[i + 2];
    out[i + 3] = a[i + 3] * b[i + 3];
}

fn lanes4_mul_f32_f32(a: &[f32], b: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        lanes4_mul_f32_f32_at(a, b, out, block * 4);
    }
}

fn lanes4_div_f32_f32_at(a: &[f32], b: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i] / b[i];
    out[i + 1] = a[i + 1] / b[i + 1];
    out[i + 2] = a[i + 2] / b[i + 2];
    out[i + 3] = a[i + 3] / b[i + 3];
}

fn lanes4_div_f32_f32(a: &[f32], b: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        lanes4_div_f32_f32_at(a, b, out, block * 4);
    }
}

fn lanes4_add_f64_f64_at(a: &[f64], b: &[f64], out: &mut [f64], i: usize) {
    out[i] = a[i] + b[i];
    out[i + 1] = a[i + 1] + b[i + 1];
    out[i + 2] = a[i + 2] + b[i + 2];
    out[i + 3] = a[i + 3] + b[i + 3];
}

fn lanes4_add_f64_f64(a: &[f64], b: &[f64], out: &mut [f64]) {
    for block in 0..out.len() / 4 {
        lanes4_add_f64_f64_at(a, b, out, block * 4);
    }
}

fn lanes4_sub_f64_f64_at(a: &[f64], b: &[f64], out: &mut [f64], i: usize) {
    out[i] = a[i] - b[i];
    out[i + 1] = a[i + 1] - b[i + 1];
    out[i + 2] = a[i + 2] - b[i + 2];
    out[i + 3] = a[i + 3] - b[i + 3];
}

fn lanes4_sub_f64_f64(a: &[f64], b: &[f64], out: &mut [f64]) {
    for block in 0..out.len() / 4 {
        lanes4_sub_f64_f64_at(a, b, out, block * 4);
    }
}

fn lanes4_mul_f64_f64_at(a: &[f64], b: &[f64], out: &mut [f64], i: usize) {
    out[i] = a[i] * b[i];
    out[i + 1] = a[i + 1] * b[i + 1];
    out[i + 2] = a[i + 2] * b[i + 2];
    out[i + 3] = a[i + 3] * b[i + 3];
}

fn lanes4_mul_f64_f64(a: &[f64], b: &[f64], out: &mut [f64]) {
    for block in 0..out.len() / 4 {
        lanes4_mul_f64_f64_at(a, b, out, block * 4);
    }
}

fn lanes4_div_f64_f64_at(a: &[f64], b: &[f64], out: &mut [f64], i: usize) {
    out[i] = a[i] / b[i];
    out[i + 1] = a[i + 1] / b[i + 1];
    out[i + 2] = a[i + 2] / b[i + 2];
    out[i + 3] = a[i + 3] / b[i + 3];
}

fn lanes4_div_f64_f64(a: &[f64], b: &[f64], out: &mut [f64]) {
    for block in 0..out.len() / 4 {
        lanes4_div_f64_f64_at(a, b, out, block * 4);
    }
}

fn lanes8_add_f32_f32_at(a: &[f32], b: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i] + b[i];
    out[i + 1] = a[i + 1] + b[i + 1];
    out[i + 2] = a[i + 2] + b[i + 2];
    out[i + 3] = a[i + 3] + b[i + 3];
    out[i + 4] = a[i + 4] + b[i + 4];
    out[i + 5] = a[i + 5] + b[i + 5];
    out[i + 6] = a[i + 6] + b[i + 6];
    out[i + 7] = a[i + 7] + b[i + 7];
}

fn lanes8_add_f32_f32(a: &[f32], b: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 8 {
        lanes8_add_f32_f32_at(a, b, out, block * 8);
    }
}

fn lanes8_sub_f32_f32_at(a: &[f32], b: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i] - b[i];
    out[i + 1] = a[i + 1] - b[i + 1];
    out[i + 2] = a[i + 2] - b[i + 2];
    out[i + 3] = a[i + 3] - b[i + 3];
    out[i + 4] = a[i + 4] - b[i + 4];
    out[i + 5] = a[i + 5] - b[i + 5];
    out[i + 6] = a[i + 6] - b[i + 6];
    out[i + 7] = a[i + 7] - b[i + 7];
}

fn lanes8_sub_f32_f32(a: &[f32], b: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 8 {
        lanes8_sub_f32_f32_at(a, b, out, block * 8);
    }
}

fn lanes8_mul_f32_f32_at(a: &[f32], b: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i] * b[i];
    out[i + 1] = a[i + 1] * b[i + 1];
    out[i + 2] = a[i + 2] * b[i + 2];
    out[i + 3] = a[i + 3] * b[i + 3];
    out[i + 4] = a[i + 4] * b[i + 4];
    out[i + 5] = a[i + 5] * b[i + 5];
    out[i + 6] = a[i + 6] * b[i + 6];
    out[i + 7] = a[i + 7] * b[i + 7];
}

fn lanes8_mul_f32_f32(a: &[f32], b: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 8 {
        lanes8_mul_f32_f32_at(a, b, out, block * 8);
    }
}

fn lanes8_div_f32_f32_at(a: &[f32], b: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i] / b[i];
    out[i + 1] = a[i + 1] / b[i + 1];
    out[i + 2] = a[i + 2] / b[i + 2];
    out[i + 3] = a[i + 3] / b[i + 3];
    out[i + 4] = a[i + 4] / b[i + 4];
    out[i + 5] = a[i + 5] / b[i + 5];
    out[i + 6] = a[i + 6] / b[i + 6];
    out[i + 7] = a[i + 7] / b[i + 7];
}

fn lanes8_div_f32_f32(a: &[f32], b: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 8 {
        lanes8_div_f32_f32_at(a, b, out, block * 8);
    }
}

fn lanes8_add_f64_f64_at(a: &[f64], b: &[f64], out: &mut [f64], i: usize) {
    out[i] = a[i] + b[i];
    out[i + 1] = a[i + 1] + b[i + 1];
    out[i + 2] = a[i + 2] + b[i + 2];
    out[i + 3] = a[i + 3] + b[i + 3];
    out[i + 4] = a[i + 4] + b[i + 4];
    out[i + 5] = a[i + 5] + b[i + 5];
    out[i + 6] = a[i + 6] + b[i + 6];
    out[i + 7] = a[i + 7] + b[i + 7];
}

fn lanes8_add_f64_f64(a: &[f64], b: &[f64], out: &mut [f64]) {
    for block in 0..out.len() / 8 {
        lanes8_add_f64_f64_at(a, b, out, block * 8);
    }
}

fn lanes8_sub_f64_f64_at(a: &[f64], b: &[f64], out: &mut [f64], i: usize) {
    out[i] = a[i] - b[i];
    out[i + 1] = a[i + 1] - b[i + 1];
    out[i + 2] = a[i + 2] - b[i + 2];
    out[i + 3] = a[i + 3] - b[i + 3];
    out[i + 4] = a[i + 4] - b[i + 4];
    out[i + 5] = a[i + 5] - b[i + 5];
    out[i + 6] = a[i + 6] - b[i + 6];
    out[i + 7] = a[i + 7] - b[i + 7];
}

fn lanes8_sub_f64_f64(a: &[f64], b: &[f64], out: &mut [f64]) {
    for block in 0..out.len() / 8 {
        lanes8_sub_f64_f64_at(a, b, out, block * 8);
    }
}

fn lanes8_mul_f64_f64_at(a: &[f64], b: &[f64], out: &mut [f64], i: usize) {
    out[i] = a[i] * b[i];
    out[i + 1] = a[i + 1] * b[i + 1];
    out[i + 2] = a[i + 2] * b[i + 2];
    out[i + 3] = a[i + 3] * b[i + 3];
    out[i + 4] = a[i + 4] * b[i + 4];
    out[i + 5] = a[i + 5] * b[i + 5];
    out[i + 6] = a[i + 6] * b[i + 6];
    out[i + 7] = a[i + 7] * b[i + 7];
}

fn lanes8_mul_f64_f64(a: &[f64], b: &[f64], out: &mut [f64]) {
    for block in 0..out.len() / 8 {
        lanes8_mul_f64_f64_at(a, b, out, block * 8);
    }
}

fn lanes8_div_f64_f64_at(a: &[f64], b: &[f64], out: &mut [f64], i: usize) {
    out[i] = a[i] / b[i];
    out[i + 1] = a[i + 1] / b[i + 1];
    out[i + 2] = a[i + 2] / b[i + 2];
    out[i + 3] = a[i + 3] / b[i + 3];
    out[i + 4] = a[i + 4] / b[i + 4];
    out[i + 5] = a[i + 5] / b[i + 5];
    out[i + 6] = a[i + 6] / b[i + 6];
    out[i + 7] = a[i + 7] / b[i + 7];
}

fn lanes8_div_f64_f64(a: &[f64], b: &[f64], out: &mut [f64]) {
    for block in 0..out.len() / 8 {
        lanes8_div_f64_f64_at(a, b, out, block * 8);
    }
}

fn lanes16_add_f32_f32_at(a: &[f32], b: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i] + b[i];
    out[i + 1] = a[i + 1] + b[i + 1];
    out[i + 2] = a[i + 2] + b[i + 2];
    out[i + 3] = a[i + 3] + b[i + 3];
    out[i + 4] = a[i + 4] + b[i + 4];
    out[i + 5] = a[i + 5] + b[i + 5];
    out[i + 6] = a[i + 6] + b[i + 6];
    out[i + 7] = a[i + 7] + b[i + 7];
    out[i + 8] = a[i + 8] + b[i + 8];
    out[i + 9] = a[i + 9] + b[i + 9];
    out[i + 10] = a[i + 10] + b[i + 10];
    out[i + 11] = a[i + 11] + b[i + 11];
    out[i + 12] = a[i + 12] + b[i + 12];
    out[i + 13] = a[i + 13] + b[i + 13];
    out[i + 14] = a[i + 14] + b[i + 14];
    out[i + 15] = a[i + 15] + b[i + 15];
}

fn lanes16_add_f32_f32(a: &[f32], b: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 16 {
        lanes16_add_f32_f32_at(a, b, out, block * 16);
    }
}

fn lanes16_sub_f32_f32_at(a: &[f32], b: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i] - b[i];
    out[i + 1] = a[i + 1] - b[i + 1];
    out[i + 2] = a[i + 2] - b[i + 2];
    out[i + 3] = a[i + 3] - b[i + 3];
    out[i + 4] = a[i + 4] - b[i + 4];
    out[i + 5] = a[i + 5] - b[i + 5];
    out[i + 6] = a[i + 6] - b[i + 6];
    out[i + 7] = a[i + 7] - b[i + 7];
    out[i + 8] = a[i + 8] - b[i + 8];
    out[i + 9] = a[i + 9] - b[i + 9];
    out[i + 10] = a[i + 10] - b[i + 10];
    out[i + 11] = a[i + 11] - b[i + 11];
    out[i + 12] = a[i + 12] - b[i + 12];
    out[i + 13] = a[i + 13] - b[i + 13];
    out[i + 14] = a[i + 14] - b[i + 14];
    out[i + 15] = a[i + 15] - b[i + 15];
}

fn lanes16_sub_f32_f32(a: &[f32], b: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 16 {
        lanes16_sub_f32_f32_at(a, b, out, block * 16);
    }
}

fn lanes16_mul_f32_f32_at(a: &[f32], b: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i] * b[i];
    out[i + 1] = a[i + 1] * b[i + 1];
    out[i + 2] = a[i + 2] * b[i + 2];
    out[i + 3] = a[i + 3] * b[i + 3];
    out[i + 4] = a[i + 4] * b[i + 4];
    out[i + 5] = a[i + 5] * b[i + 5];
    out[i + 6] = a[i + 6] * b[i + 6];
    out[i + 7] = a[i + 7] * b[i + 7];
    out[i + 8] = a[i + 8] * b[i + 8];
    out[i + 9] = a[i + 9] * b[i + 9];
    out[i + 10] = a[i + 10] * b[i + 10];
    out[i + 11] = a[i + 11] * b[i + 11];
    out[i + 12] = a[i + 12] * b[i + 12];
    out[i + 13] = a[i + 13] * b[i + 13];
    out[i + 14] = a[i + 14] * b[i + 14];
    out[i + 15] = a[i + 15] * b[i + 15];
}

fn lanes16_mul_f32_f32(a: &[f32], b: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 16 {
        lanes16_mul_f32_f32_at(a, b, out, block * 16);
    }
}

fn lanes16_div_f32_f32_at(a: &[f32], b: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i] / b[i];
    out[i + 1] = a[i + 1] / b[i + 1];
    out[i + 2] = a[i + 2] / b[i + 2];
    out[i + 3] = a[i + 3] / b[i + 3];
    out[i + 4] = a[i + 4] / b[i + 4];
    out[i + 5] = a[i + 5] / b[i + 5];
    out[i + 6] = a[i + 6] / b[i + 6];
    out[i + 7] = a[i + 7] / b[i + 7];
    out[i + 8] = a[i + 8] / b[i + 8];
    out[i + 9] = a[i + 9] / b[i + 9];
    out[i + 10] = a[i + 10] / b[i + 10];
    out[i + 11] = a[i + 11] / b[i + 11];
    out[i + 12] = a[i + 12] / b[i + 12];
    out[i + 13] = a[i + 13] / b[i + 13];
    out[i + 14] = a[i + 14] / b[i + 14];
    out[i + 15] = a[i + 15] / b[i + 15];
}

fn lanes16_div_f32_f32(a: &[f32], b: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 16 {
        lanes16_div_f32_f32_at(a, b, out, block * 16);
    }
}

fn lanes2_reverse_bits_u64_at(a: &[u64], out: &mut [u64], i: usize) {
    out[i] = a[i].reverse_bits();
    out[i + 1] = a[i + 1].reverse_bits();
}

fn lanes2_reverse_bits_u64(a: &[u64], out: &mut [u64]) {
    for block in 0..out.len() / 2 {
        lanes2_reverse_bits_u64_at(a, out, block * 2);
    }
}

fn lanes_u64_to_u64(rounds: usize, n: usize, apply: fn(&[u64], &mut [u64])) -> (u128, u64) {
    let mut state = 37u64;
    let a: Vec<u64> = (0..n)
        .map(|_| {
            state = next(state);
            (state | 16) as u64
        })
        .collect();
    let mut out = vec![0u64; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_u64(&out, 14695981039346656037),
    )
}

fn lanes4_reverse_bits_u64_at(a: &[u64], out: &mut [u64], i: usize) {
    out[i] = a[i].reverse_bits();
    out[i + 1] = a[i + 1].reverse_bits();
    out[i + 2] = a[i + 2].reverse_bits();
    out[i + 3] = a[i + 3].reverse_bits();
}

fn lanes4_reverse_bits_u64(a: &[u64], out: &mut [u64]) {
    for block in 0..out.len() / 4 {
        lanes4_reverse_bits_u64_at(a, out, block * 4);
    }
}

fn lanes4_reverse_bits_u32_at(a: &[u32], out: &mut [u32], i: usize) {
    out[i] = a[i].reverse_bits();
    out[i + 1] = a[i + 1].reverse_bits();
    out[i + 2] = a[i + 2].reverse_bits();
    out[i + 3] = a[i + 3].reverse_bits();
}

fn lanes4_reverse_bits_u32(a: &[u32], out: &mut [u32]) {
    for block in 0..out.len() / 4 {
        lanes4_reverse_bits_u32_at(a, out, block * 4);
    }
}

fn lanes_u32_to_u32(rounds: usize, n: usize, apply: fn(&[u32], &mut [u32])) -> (u128, u64) {
    let mut state = 37u64;
    let a: Vec<u32> = (0..n)
        .map(|_| {
            state = next(state);
            (state | 16) as u32
        })
        .collect();
    let mut out = vec![0u32; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_u32(&out, 14695981039346656037),
    )
}

fn lanes8_reverse_bits_u32_at(a: &[u32], out: &mut [u32], i: usize) {
    out[i] = a[i].reverse_bits();
    out[i + 1] = a[i + 1].reverse_bits();
    out[i + 2] = a[i + 2].reverse_bits();
    out[i + 3] = a[i + 3].reverse_bits();
    out[i + 4] = a[i + 4].reverse_bits();
    out[i + 5] = a[i + 5].reverse_bits();
    out[i + 6] = a[i + 6].reverse_bits();
    out[i + 7] = a[i + 7].reverse_bits();
}

fn lanes8_reverse_bits_u32(a: &[u32], out: &mut [u32]) {
    for block in 0..out.len() / 8 {
        lanes8_reverse_bits_u32_at(a, out, block * 8);
    }
}

fn hash_u16(data: &[u16], seed: u64) -> u64 {
    data.iter()
        .fold(seed, |h, &x| (h ^ (x as u64)).wrapping_mul(1099511628211))
}

fn lanes8_reverse_bits_u16_at(a: &[u16], out: &mut [u16], i: usize) {
    out[i] = a[i].reverse_bits();
    out[i + 1] = a[i + 1].reverse_bits();
    out[i + 2] = a[i + 2].reverse_bits();
    out[i + 3] = a[i + 3].reverse_bits();
    out[i + 4] = a[i + 4].reverse_bits();
    out[i + 5] = a[i + 5].reverse_bits();
    out[i + 6] = a[i + 6].reverse_bits();
    out[i + 7] = a[i + 7].reverse_bits();
}

fn lanes8_reverse_bits_u16(a: &[u16], out: &mut [u16]) {
    for block in 0..out.len() / 8 {
        lanes8_reverse_bits_u16_at(a, out, block * 8);
    }
}

fn lanes_u16_to_u16(rounds: usize, n: usize, apply: fn(&[u16], &mut [u16])) -> (u128, u64) {
    let mut state = 37u64;
    let a: Vec<u16> = (0..n)
        .map(|_| {
            state = next(state);
            (state | 16) as u16
        })
        .collect();
    let mut out = vec![0u16; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_u16(&out, 14695981039346656037),
    )
}

fn lanes16_reverse_bits_u16_at(a: &[u16], out: &mut [u16], i: usize) {
    out[i] = a[i].reverse_bits();
    out[i + 1] = a[i + 1].reverse_bits();
    out[i + 2] = a[i + 2].reverse_bits();
    out[i + 3] = a[i + 3].reverse_bits();
    out[i + 4] = a[i + 4].reverse_bits();
    out[i + 5] = a[i + 5].reverse_bits();
    out[i + 6] = a[i + 6].reverse_bits();
    out[i + 7] = a[i + 7].reverse_bits();
    out[i + 8] = a[i + 8].reverse_bits();
    out[i + 9] = a[i + 9].reverse_bits();
    out[i + 10] = a[i + 10].reverse_bits();
    out[i + 11] = a[i + 11].reverse_bits();
    out[i + 12] = a[i + 12].reverse_bits();
    out[i + 13] = a[i + 13].reverse_bits();
    out[i + 14] = a[i + 14].reverse_bits();
    out[i + 15] = a[i + 15].reverse_bits();
}

fn lanes16_reverse_bits_u16(a: &[u16], out: &mut [u16]) {
    for block in 0..out.len() / 16 {
        lanes16_reverse_bits_u16_at(a, out, block * 16);
    }
}

fn lanes16_reverse_bits_u8_at(a: &[u8], out: &mut [u8], i: usize) {
    out[i] = a[i].reverse_bits();
    out[i + 1] = a[i + 1].reverse_bits();
    out[i + 2] = a[i + 2].reverse_bits();
    out[i + 3] = a[i + 3].reverse_bits();
    out[i + 4] = a[i + 4].reverse_bits();
    out[i + 5] = a[i + 5].reverse_bits();
    out[i + 6] = a[i + 6].reverse_bits();
    out[i + 7] = a[i + 7].reverse_bits();
    out[i + 8] = a[i + 8].reverse_bits();
    out[i + 9] = a[i + 9].reverse_bits();
    out[i + 10] = a[i + 10].reverse_bits();
    out[i + 11] = a[i + 11].reverse_bits();
    out[i + 12] = a[i + 12].reverse_bits();
    out[i + 13] = a[i + 13].reverse_bits();
    out[i + 14] = a[i + 14].reverse_bits();
    out[i + 15] = a[i + 15].reverse_bits();
}

fn lanes16_reverse_bits_u8(a: &[u8], out: &mut [u8]) {
    for block in 0..out.len() / 16 {
        lanes16_reverse_bits_u8_at(a, out, block * 16);
    }
}

fn lanes_u8_to_u8(rounds: usize, n: usize, apply: fn(&[u8], &mut [u8])) -> (u128, u64) {
    let mut state = 37u64;
    let a: Vec<u8> = (0..n)
        .map(|_| {
            state = next(state);
            (state | 16) as u8
        })
        .collect();
    let mut out = vec![0u8; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_u8(&out, 14695981039346656037),
    )
}

fn lanes32_reverse_bits_u8_at(a: &[u8], out: &mut [u8], i: usize) {
    out[i] = a[i].reverse_bits();
    out[i + 1] = a[i + 1].reverse_bits();
    out[i + 2] = a[i + 2].reverse_bits();
    out[i + 3] = a[i + 3].reverse_bits();
    out[i + 4] = a[i + 4].reverse_bits();
    out[i + 5] = a[i + 5].reverse_bits();
    out[i + 6] = a[i + 6].reverse_bits();
    out[i + 7] = a[i + 7].reverse_bits();
    out[i + 8] = a[i + 8].reverse_bits();
    out[i + 9] = a[i + 9].reverse_bits();
    out[i + 10] = a[i + 10].reverse_bits();
    out[i + 11] = a[i + 11].reverse_bits();
    out[i + 12] = a[i + 12].reverse_bits();
    out[i + 13] = a[i + 13].reverse_bits();
    out[i + 14] = a[i + 14].reverse_bits();
    out[i + 15] = a[i + 15].reverse_bits();
    out[i + 16] = a[i + 16].reverse_bits();
    out[i + 17] = a[i + 17].reverse_bits();
    out[i + 18] = a[i + 18].reverse_bits();
    out[i + 19] = a[i + 19].reverse_bits();
    out[i + 20] = a[i + 20].reverse_bits();
    out[i + 21] = a[i + 21].reverse_bits();
    out[i + 22] = a[i + 22].reverse_bits();
    out[i + 23] = a[i + 23].reverse_bits();
    out[i + 24] = a[i + 24].reverse_bits();
    out[i + 25] = a[i + 25].reverse_bits();
    out[i + 26] = a[i + 26].reverse_bits();
    out[i + 27] = a[i + 27].reverse_bits();
    out[i + 28] = a[i + 28].reverse_bits();
    out[i + 29] = a[i + 29].reverse_bits();
    out[i + 30] = a[i + 30].reverse_bits();
    out[i + 31] = a[i + 31].reverse_bits();
}

fn lanes32_reverse_bits_u8(a: &[u8], out: &mut [u8]) {
    for block in 0..out.len() / 32 {
        lanes32_reverse_bits_u8_at(a, out, block * 32);
    }
}

fn lanes2_swap_bytes_u64_at(a: &[u64], out: &mut [u64], i: usize) {
    out[i] = a[i].swap_bytes();
    out[i + 1] = a[i + 1].swap_bytes();
}

fn lanes2_swap_bytes_u64(a: &[u64], out: &mut [u64]) {
    for block in 0..out.len() / 2 {
        lanes2_swap_bytes_u64_at(a, out, block * 2);
    }
}

fn lanes4_swap_bytes_u64_at(a: &[u64], out: &mut [u64], i: usize) {
    out[i] = a[i].swap_bytes();
    out[i + 1] = a[i + 1].swap_bytes();
    out[i + 2] = a[i + 2].swap_bytes();
    out[i + 3] = a[i + 3].swap_bytes();
}

fn lanes4_swap_bytes_u64(a: &[u64], out: &mut [u64]) {
    for block in 0..out.len() / 4 {
        lanes4_swap_bytes_u64_at(a, out, block * 4);
    }
}

fn lanes4_swap_bytes_u32_at(a: &[u32], out: &mut [u32], i: usize) {
    out[i] = a[i].swap_bytes();
    out[i + 1] = a[i + 1].swap_bytes();
    out[i + 2] = a[i + 2].swap_bytes();
    out[i + 3] = a[i + 3].swap_bytes();
}

fn lanes4_swap_bytes_u32(a: &[u32], out: &mut [u32]) {
    for block in 0..out.len() / 4 {
        lanes4_swap_bytes_u32_at(a, out, block * 4);
    }
}

fn lanes8_swap_bytes_u32_at(a: &[u32], out: &mut [u32], i: usize) {
    out[i] = a[i].swap_bytes();
    out[i + 1] = a[i + 1].swap_bytes();
    out[i + 2] = a[i + 2].swap_bytes();
    out[i + 3] = a[i + 3].swap_bytes();
    out[i + 4] = a[i + 4].swap_bytes();
    out[i + 5] = a[i + 5].swap_bytes();
    out[i + 6] = a[i + 6].swap_bytes();
    out[i + 7] = a[i + 7].swap_bytes();
}

fn lanes8_swap_bytes_u32(a: &[u32], out: &mut [u32]) {
    for block in 0..out.len() / 8 {
        lanes8_swap_bytes_u32_at(a, out, block * 8);
    }
}

fn lanes8_swap_bytes_u16_at(a: &[u16], out: &mut [u16], i: usize) {
    out[i] = a[i].swap_bytes();
    out[i + 1] = a[i + 1].swap_bytes();
    out[i + 2] = a[i + 2].swap_bytes();
    out[i + 3] = a[i + 3].swap_bytes();
    out[i + 4] = a[i + 4].swap_bytes();
    out[i + 5] = a[i + 5].swap_bytes();
    out[i + 6] = a[i + 6].swap_bytes();
    out[i + 7] = a[i + 7].swap_bytes();
}

fn lanes8_swap_bytes_u16(a: &[u16], out: &mut [u16]) {
    for block in 0..out.len() / 8 {
        lanes8_swap_bytes_u16_at(a, out, block * 8);
    }
}

fn lanes16_swap_bytes_u16_at(a: &[u16], out: &mut [u16], i: usize) {
    out[i] = a[i].swap_bytes();
    out[i + 1] = a[i + 1].swap_bytes();
    out[i + 2] = a[i + 2].swap_bytes();
    out[i + 3] = a[i + 3].swap_bytes();
    out[i + 4] = a[i + 4].swap_bytes();
    out[i + 5] = a[i + 5].swap_bytes();
    out[i + 6] = a[i + 6].swap_bytes();
    out[i + 7] = a[i + 7].swap_bytes();
    out[i + 8] = a[i + 8].swap_bytes();
    out[i + 9] = a[i + 9].swap_bytes();
    out[i + 10] = a[i + 10].swap_bytes();
    out[i + 11] = a[i + 11].swap_bytes();
    out[i + 12] = a[i + 12].swap_bytes();
    out[i + 13] = a[i + 13].swap_bytes();
    out[i + 14] = a[i + 14].swap_bytes();
    out[i + 15] = a[i + 15].swap_bytes();
}

fn lanes16_swap_bytes_u16(a: &[u16], out: &mut [u16]) {
    for block in 0..out.len() / 16 {
        lanes16_swap_bytes_u16_at(a, out, block * 16);
    }
}

fn lanes2_leading_zeros_u64_at(a: &[u64], out: &mut [u64], i: usize) {
    out[i] = a[i].leading_zeros() as u64;
    out[i + 1] = a[i + 1].leading_zeros() as u64;
}

fn lanes2_leading_zeros_u64(a: &[u64], out: &mut [u64]) {
    for block in 0..out.len() / 2 {
        lanes2_leading_zeros_u64_at(a, out, block * 2);
    }
}

fn lanes4_leading_zeros_u64_at(a: &[u64], out: &mut [u64], i: usize) {
    out[i] = a[i].leading_zeros() as u64;
    out[i + 1] = a[i + 1].leading_zeros() as u64;
    out[i + 2] = a[i + 2].leading_zeros() as u64;
    out[i + 3] = a[i + 3].leading_zeros() as u64;
}

fn lanes4_leading_zeros_u64(a: &[u64], out: &mut [u64]) {
    for block in 0..out.len() / 4 {
        lanes4_leading_zeros_u64_at(a, out, block * 4);
    }
}

fn lanes4_leading_zeros_u32_at(a: &[u32], out: &mut [u32], i: usize) {
    out[i] = a[i].leading_zeros();
    out[i + 1] = a[i + 1].leading_zeros();
    out[i + 2] = a[i + 2].leading_zeros();
    out[i + 3] = a[i + 3].leading_zeros();
}

fn lanes4_leading_zeros_u32(a: &[u32], out: &mut [u32]) {
    for block in 0..out.len() / 4 {
        lanes4_leading_zeros_u32_at(a, out, block * 4);
    }
}

fn lanes8_leading_zeros_u32_at(a: &[u32], out: &mut [u32], i: usize) {
    out[i] = a[i].leading_zeros();
    out[i + 1] = a[i + 1].leading_zeros();
    out[i + 2] = a[i + 2].leading_zeros();
    out[i + 3] = a[i + 3].leading_zeros();
    out[i + 4] = a[i + 4].leading_zeros();
    out[i + 5] = a[i + 5].leading_zeros();
    out[i + 6] = a[i + 6].leading_zeros();
    out[i + 7] = a[i + 7].leading_zeros();
}

fn lanes8_leading_zeros_u32(a: &[u32], out: &mut [u32]) {
    for block in 0..out.len() / 8 {
        lanes8_leading_zeros_u32_at(a, out, block * 8);
    }
}

fn lanes8_leading_zeros_u16_at(a: &[u16], out: &mut [u16], i: usize) {
    out[i] = a[i].leading_zeros() as u16;
    out[i + 1] = a[i + 1].leading_zeros() as u16;
    out[i + 2] = a[i + 2].leading_zeros() as u16;
    out[i + 3] = a[i + 3].leading_zeros() as u16;
    out[i + 4] = a[i + 4].leading_zeros() as u16;
    out[i + 5] = a[i + 5].leading_zeros() as u16;
    out[i + 6] = a[i + 6].leading_zeros() as u16;
    out[i + 7] = a[i + 7].leading_zeros() as u16;
}

fn lanes8_leading_zeros_u16(a: &[u16], out: &mut [u16]) {
    for block in 0..out.len() / 8 {
        lanes8_leading_zeros_u16_at(a, out, block * 8);
    }
}

fn lanes16_leading_zeros_u16_at(a: &[u16], out: &mut [u16], i: usize) {
    out[i] = a[i].leading_zeros() as u16;
    out[i + 1] = a[i + 1].leading_zeros() as u16;
    out[i + 2] = a[i + 2].leading_zeros() as u16;
    out[i + 3] = a[i + 3].leading_zeros() as u16;
    out[i + 4] = a[i + 4].leading_zeros() as u16;
    out[i + 5] = a[i + 5].leading_zeros() as u16;
    out[i + 6] = a[i + 6].leading_zeros() as u16;
    out[i + 7] = a[i + 7].leading_zeros() as u16;
    out[i + 8] = a[i + 8].leading_zeros() as u16;
    out[i + 9] = a[i + 9].leading_zeros() as u16;
    out[i + 10] = a[i + 10].leading_zeros() as u16;
    out[i + 11] = a[i + 11].leading_zeros() as u16;
    out[i + 12] = a[i + 12].leading_zeros() as u16;
    out[i + 13] = a[i + 13].leading_zeros() as u16;
    out[i + 14] = a[i + 14].leading_zeros() as u16;
    out[i + 15] = a[i + 15].leading_zeros() as u16;
}

fn lanes16_leading_zeros_u16(a: &[u16], out: &mut [u16]) {
    for block in 0..out.len() / 16 {
        lanes16_leading_zeros_u16_at(a, out, block * 16);
    }
}

fn lanes16_leading_zeros_u8_at(a: &[u8], out: &mut [u8], i: usize) {
    out[i] = a[i].leading_zeros() as u8;
    out[i + 1] = a[i + 1].leading_zeros() as u8;
    out[i + 2] = a[i + 2].leading_zeros() as u8;
    out[i + 3] = a[i + 3].leading_zeros() as u8;
    out[i + 4] = a[i + 4].leading_zeros() as u8;
    out[i + 5] = a[i + 5].leading_zeros() as u8;
    out[i + 6] = a[i + 6].leading_zeros() as u8;
    out[i + 7] = a[i + 7].leading_zeros() as u8;
    out[i + 8] = a[i + 8].leading_zeros() as u8;
    out[i + 9] = a[i + 9].leading_zeros() as u8;
    out[i + 10] = a[i + 10].leading_zeros() as u8;
    out[i + 11] = a[i + 11].leading_zeros() as u8;
    out[i + 12] = a[i + 12].leading_zeros() as u8;
    out[i + 13] = a[i + 13].leading_zeros() as u8;
    out[i + 14] = a[i + 14].leading_zeros() as u8;
    out[i + 15] = a[i + 15].leading_zeros() as u8;
}

fn lanes16_leading_zeros_u8(a: &[u8], out: &mut [u8]) {
    for block in 0..out.len() / 16 {
        lanes16_leading_zeros_u8_at(a, out, block * 16);
    }
}

fn lanes32_leading_zeros_u8_at(a: &[u8], out: &mut [u8], i: usize) {
    out[i] = a[i].leading_zeros() as u8;
    out[i + 1] = a[i + 1].leading_zeros() as u8;
    out[i + 2] = a[i + 2].leading_zeros() as u8;
    out[i + 3] = a[i + 3].leading_zeros() as u8;
    out[i + 4] = a[i + 4].leading_zeros() as u8;
    out[i + 5] = a[i + 5].leading_zeros() as u8;
    out[i + 6] = a[i + 6].leading_zeros() as u8;
    out[i + 7] = a[i + 7].leading_zeros() as u8;
    out[i + 8] = a[i + 8].leading_zeros() as u8;
    out[i + 9] = a[i + 9].leading_zeros() as u8;
    out[i + 10] = a[i + 10].leading_zeros() as u8;
    out[i + 11] = a[i + 11].leading_zeros() as u8;
    out[i + 12] = a[i + 12].leading_zeros() as u8;
    out[i + 13] = a[i + 13].leading_zeros() as u8;
    out[i + 14] = a[i + 14].leading_zeros() as u8;
    out[i + 15] = a[i + 15].leading_zeros() as u8;
    out[i + 16] = a[i + 16].leading_zeros() as u8;
    out[i + 17] = a[i + 17].leading_zeros() as u8;
    out[i + 18] = a[i + 18].leading_zeros() as u8;
    out[i + 19] = a[i + 19].leading_zeros() as u8;
    out[i + 20] = a[i + 20].leading_zeros() as u8;
    out[i + 21] = a[i + 21].leading_zeros() as u8;
    out[i + 22] = a[i + 22].leading_zeros() as u8;
    out[i + 23] = a[i + 23].leading_zeros() as u8;
    out[i + 24] = a[i + 24].leading_zeros() as u8;
    out[i + 25] = a[i + 25].leading_zeros() as u8;
    out[i + 26] = a[i + 26].leading_zeros() as u8;
    out[i + 27] = a[i + 27].leading_zeros() as u8;
    out[i + 28] = a[i + 28].leading_zeros() as u8;
    out[i + 29] = a[i + 29].leading_zeros() as u8;
    out[i + 30] = a[i + 30].leading_zeros() as u8;
    out[i + 31] = a[i + 31].leading_zeros() as u8;
}

fn lanes32_leading_zeros_u8(a: &[u8], out: &mut [u8]) {
    for block in 0..out.len() / 32 {
        lanes32_leading_zeros_u8_at(a, out, block * 32);
    }
}

fn lanes2_count_ones_u64_at(a: &[u64], out: &mut [u64], i: usize) {
    out[i] = a[i].count_ones() as u64;
    out[i + 1] = a[i + 1].count_ones() as u64;
}

fn lanes2_count_ones_u64(a: &[u64], out: &mut [u64]) {
    for block in 0..out.len() / 2 {
        lanes2_count_ones_u64_at(a, out, block * 2);
    }
}

fn lanes4_count_ones_u64_at(a: &[u64], out: &mut [u64], i: usize) {
    out[i] = a[i].count_ones() as u64;
    out[i + 1] = a[i + 1].count_ones() as u64;
    out[i + 2] = a[i + 2].count_ones() as u64;
    out[i + 3] = a[i + 3].count_ones() as u64;
}

fn lanes4_count_ones_u64(a: &[u64], out: &mut [u64]) {
    for block in 0..out.len() / 4 {
        lanes4_count_ones_u64_at(a, out, block * 4);
    }
}

fn lanes4_count_ones_u32_at(a: &[u32], out: &mut [u32], i: usize) {
    out[i] = a[i].count_ones();
    out[i + 1] = a[i + 1].count_ones();
    out[i + 2] = a[i + 2].count_ones();
    out[i + 3] = a[i + 3].count_ones();
}

fn lanes4_count_ones_u32(a: &[u32], out: &mut [u32]) {
    for block in 0..out.len() / 4 {
        lanes4_count_ones_u32_at(a, out, block * 4);
    }
}

fn lanes8_count_ones_u32_at(a: &[u32], out: &mut [u32], i: usize) {
    out[i] = a[i].count_ones();
    out[i + 1] = a[i + 1].count_ones();
    out[i + 2] = a[i + 2].count_ones();
    out[i + 3] = a[i + 3].count_ones();
    out[i + 4] = a[i + 4].count_ones();
    out[i + 5] = a[i + 5].count_ones();
    out[i + 6] = a[i + 6].count_ones();
    out[i + 7] = a[i + 7].count_ones();
}

fn lanes8_count_ones_u32(a: &[u32], out: &mut [u32]) {
    for block in 0..out.len() / 8 {
        lanes8_count_ones_u32_at(a, out, block * 8);
    }
}

fn lanes8_count_ones_u16_at(a: &[u16], out: &mut [u16], i: usize) {
    out[i] = a[i].count_ones() as u16;
    out[i + 1] = a[i + 1].count_ones() as u16;
    out[i + 2] = a[i + 2].count_ones() as u16;
    out[i + 3] = a[i + 3].count_ones() as u16;
    out[i + 4] = a[i + 4].count_ones() as u16;
    out[i + 5] = a[i + 5].count_ones() as u16;
    out[i + 6] = a[i + 6].count_ones() as u16;
    out[i + 7] = a[i + 7].count_ones() as u16;
}

fn lanes8_count_ones_u16(a: &[u16], out: &mut [u16]) {
    for block in 0..out.len() / 8 {
        lanes8_count_ones_u16_at(a, out, block * 8);
    }
}

fn lanes16_count_ones_u16_at(a: &[u16], out: &mut [u16], i: usize) {
    out[i] = a[i].count_ones() as u16;
    out[i + 1] = a[i + 1].count_ones() as u16;
    out[i + 2] = a[i + 2].count_ones() as u16;
    out[i + 3] = a[i + 3].count_ones() as u16;
    out[i + 4] = a[i + 4].count_ones() as u16;
    out[i + 5] = a[i + 5].count_ones() as u16;
    out[i + 6] = a[i + 6].count_ones() as u16;
    out[i + 7] = a[i + 7].count_ones() as u16;
    out[i + 8] = a[i + 8].count_ones() as u16;
    out[i + 9] = a[i + 9].count_ones() as u16;
    out[i + 10] = a[i + 10].count_ones() as u16;
    out[i + 11] = a[i + 11].count_ones() as u16;
    out[i + 12] = a[i + 12].count_ones() as u16;
    out[i + 13] = a[i + 13].count_ones() as u16;
    out[i + 14] = a[i + 14].count_ones() as u16;
    out[i + 15] = a[i + 15].count_ones() as u16;
}

fn lanes16_count_ones_u16(a: &[u16], out: &mut [u16]) {
    for block in 0..out.len() / 16 {
        lanes16_count_ones_u16_at(a, out, block * 16);
    }
}

fn lanes16_count_ones_u8_at(a: &[u8], out: &mut [u8], i: usize) {
    out[i] = a[i].count_ones() as u8;
    out[i + 1] = a[i + 1].count_ones() as u8;
    out[i + 2] = a[i + 2].count_ones() as u8;
    out[i + 3] = a[i + 3].count_ones() as u8;
    out[i + 4] = a[i + 4].count_ones() as u8;
    out[i + 5] = a[i + 5].count_ones() as u8;
    out[i + 6] = a[i + 6].count_ones() as u8;
    out[i + 7] = a[i + 7].count_ones() as u8;
    out[i + 8] = a[i + 8].count_ones() as u8;
    out[i + 9] = a[i + 9].count_ones() as u8;
    out[i + 10] = a[i + 10].count_ones() as u8;
    out[i + 11] = a[i + 11].count_ones() as u8;
    out[i + 12] = a[i + 12].count_ones() as u8;
    out[i + 13] = a[i + 13].count_ones() as u8;
    out[i + 14] = a[i + 14].count_ones() as u8;
    out[i + 15] = a[i + 15].count_ones() as u8;
}

fn lanes16_count_ones_u8(a: &[u8], out: &mut [u8]) {
    for block in 0..out.len() / 16 {
        lanes16_count_ones_u8_at(a, out, block * 16);
    }
}

fn lanes32_count_ones_u8_at(a: &[u8], out: &mut [u8], i: usize) {
    out[i] = a[i].count_ones() as u8;
    out[i + 1] = a[i + 1].count_ones() as u8;
    out[i + 2] = a[i + 2].count_ones() as u8;
    out[i + 3] = a[i + 3].count_ones() as u8;
    out[i + 4] = a[i + 4].count_ones() as u8;
    out[i + 5] = a[i + 5].count_ones() as u8;
    out[i + 6] = a[i + 6].count_ones() as u8;
    out[i + 7] = a[i + 7].count_ones() as u8;
    out[i + 8] = a[i + 8].count_ones() as u8;
    out[i + 9] = a[i + 9].count_ones() as u8;
    out[i + 10] = a[i + 10].count_ones() as u8;
    out[i + 11] = a[i + 11].count_ones() as u8;
    out[i + 12] = a[i + 12].count_ones() as u8;
    out[i + 13] = a[i + 13].count_ones() as u8;
    out[i + 14] = a[i + 14].count_ones() as u8;
    out[i + 15] = a[i + 15].count_ones() as u8;
    out[i + 16] = a[i + 16].count_ones() as u8;
    out[i + 17] = a[i + 17].count_ones() as u8;
    out[i + 18] = a[i + 18].count_ones() as u8;
    out[i + 19] = a[i + 19].count_ones() as u8;
    out[i + 20] = a[i + 20].count_ones() as u8;
    out[i + 21] = a[i + 21].count_ones() as u8;
    out[i + 22] = a[i + 22].count_ones() as u8;
    out[i + 23] = a[i + 23].count_ones() as u8;
    out[i + 24] = a[i + 24].count_ones() as u8;
    out[i + 25] = a[i + 25].count_ones() as u8;
    out[i + 26] = a[i + 26].count_ones() as u8;
    out[i + 27] = a[i + 27].count_ones() as u8;
    out[i + 28] = a[i + 28].count_ones() as u8;
    out[i + 29] = a[i + 29].count_ones() as u8;
    out[i + 30] = a[i + 30].count_ones() as u8;
    out[i + 31] = a[i + 31].count_ones() as u8;
}

fn lanes32_count_ones_u8(a: &[u8], out: &mut [u8]) {
    for block in 0..out.len() / 32 {
        lanes32_count_ones_u8_at(a, out, block * 32);
    }
}

fn lanes2_trailing_zeros_u64_at(a: &[u64], out: &mut [u64], i: usize) {
    out[i] = a[i].trailing_zeros() as u64;
    out[i + 1] = a[i + 1].trailing_zeros() as u64;
}

fn lanes2_trailing_zeros_u64(a: &[u64], out: &mut [u64]) {
    for block in 0..out.len() / 2 {
        lanes2_trailing_zeros_u64_at(a, out, block * 2);
    }
}

fn lanes4_trailing_zeros_u64_at(a: &[u64], out: &mut [u64], i: usize) {
    out[i] = a[i].trailing_zeros() as u64;
    out[i + 1] = a[i + 1].trailing_zeros() as u64;
    out[i + 2] = a[i + 2].trailing_zeros() as u64;
    out[i + 3] = a[i + 3].trailing_zeros() as u64;
}

fn lanes4_trailing_zeros_u64(a: &[u64], out: &mut [u64]) {
    for block in 0..out.len() / 4 {
        lanes4_trailing_zeros_u64_at(a, out, block * 4);
    }
}

fn lanes4_trailing_zeros_u32_at(a: &[u32], out: &mut [u32], i: usize) {
    out[i] = a[i].trailing_zeros();
    out[i + 1] = a[i + 1].trailing_zeros();
    out[i + 2] = a[i + 2].trailing_zeros();
    out[i + 3] = a[i + 3].trailing_zeros();
}

fn lanes4_trailing_zeros_u32(a: &[u32], out: &mut [u32]) {
    for block in 0..out.len() / 4 {
        lanes4_trailing_zeros_u32_at(a, out, block * 4);
    }
}

fn lanes8_trailing_zeros_u32_at(a: &[u32], out: &mut [u32], i: usize) {
    out[i] = a[i].trailing_zeros();
    out[i + 1] = a[i + 1].trailing_zeros();
    out[i + 2] = a[i + 2].trailing_zeros();
    out[i + 3] = a[i + 3].trailing_zeros();
    out[i + 4] = a[i + 4].trailing_zeros();
    out[i + 5] = a[i + 5].trailing_zeros();
    out[i + 6] = a[i + 6].trailing_zeros();
    out[i + 7] = a[i + 7].trailing_zeros();
}

fn lanes8_trailing_zeros_u32(a: &[u32], out: &mut [u32]) {
    for block in 0..out.len() / 8 {
        lanes8_trailing_zeros_u32_at(a, out, block * 8);
    }
}

fn lanes8_trailing_zeros_u16_at(a: &[u16], out: &mut [u16], i: usize) {
    out[i] = a[i].trailing_zeros() as u16;
    out[i + 1] = a[i + 1].trailing_zeros() as u16;
    out[i + 2] = a[i + 2].trailing_zeros() as u16;
    out[i + 3] = a[i + 3].trailing_zeros() as u16;
    out[i + 4] = a[i + 4].trailing_zeros() as u16;
    out[i + 5] = a[i + 5].trailing_zeros() as u16;
    out[i + 6] = a[i + 6].trailing_zeros() as u16;
    out[i + 7] = a[i + 7].trailing_zeros() as u16;
}

fn lanes8_trailing_zeros_u16(a: &[u16], out: &mut [u16]) {
    for block in 0..out.len() / 8 {
        lanes8_trailing_zeros_u16_at(a, out, block * 8);
    }
}

fn lanes16_trailing_zeros_u16_at(a: &[u16], out: &mut [u16], i: usize) {
    out[i] = a[i].trailing_zeros() as u16;
    out[i + 1] = a[i + 1].trailing_zeros() as u16;
    out[i + 2] = a[i + 2].trailing_zeros() as u16;
    out[i + 3] = a[i + 3].trailing_zeros() as u16;
    out[i + 4] = a[i + 4].trailing_zeros() as u16;
    out[i + 5] = a[i + 5].trailing_zeros() as u16;
    out[i + 6] = a[i + 6].trailing_zeros() as u16;
    out[i + 7] = a[i + 7].trailing_zeros() as u16;
    out[i + 8] = a[i + 8].trailing_zeros() as u16;
    out[i + 9] = a[i + 9].trailing_zeros() as u16;
    out[i + 10] = a[i + 10].trailing_zeros() as u16;
    out[i + 11] = a[i + 11].trailing_zeros() as u16;
    out[i + 12] = a[i + 12].trailing_zeros() as u16;
    out[i + 13] = a[i + 13].trailing_zeros() as u16;
    out[i + 14] = a[i + 14].trailing_zeros() as u16;
    out[i + 15] = a[i + 15].trailing_zeros() as u16;
}

fn lanes16_trailing_zeros_u16(a: &[u16], out: &mut [u16]) {
    for block in 0..out.len() / 16 {
        lanes16_trailing_zeros_u16_at(a, out, block * 16);
    }
}

fn lanes16_trailing_zeros_u8_at(a: &[u8], out: &mut [u8], i: usize) {
    out[i] = a[i].trailing_zeros() as u8;
    out[i + 1] = a[i + 1].trailing_zeros() as u8;
    out[i + 2] = a[i + 2].trailing_zeros() as u8;
    out[i + 3] = a[i + 3].trailing_zeros() as u8;
    out[i + 4] = a[i + 4].trailing_zeros() as u8;
    out[i + 5] = a[i + 5].trailing_zeros() as u8;
    out[i + 6] = a[i + 6].trailing_zeros() as u8;
    out[i + 7] = a[i + 7].trailing_zeros() as u8;
    out[i + 8] = a[i + 8].trailing_zeros() as u8;
    out[i + 9] = a[i + 9].trailing_zeros() as u8;
    out[i + 10] = a[i + 10].trailing_zeros() as u8;
    out[i + 11] = a[i + 11].trailing_zeros() as u8;
    out[i + 12] = a[i + 12].trailing_zeros() as u8;
    out[i + 13] = a[i + 13].trailing_zeros() as u8;
    out[i + 14] = a[i + 14].trailing_zeros() as u8;
    out[i + 15] = a[i + 15].trailing_zeros() as u8;
}

fn lanes16_trailing_zeros_u8(a: &[u8], out: &mut [u8]) {
    for block in 0..out.len() / 16 {
        lanes16_trailing_zeros_u8_at(a, out, block * 16);
    }
}

fn lanes32_trailing_zeros_u8_at(a: &[u8], out: &mut [u8], i: usize) {
    out[i] = a[i].trailing_zeros() as u8;
    out[i + 1] = a[i + 1].trailing_zeros() as u8;
    out[i + 2] = a[i + 2].trailing_zeros() as u8;
    out[i + 3] = a[i + 3].trailing_zeros() as u8;
    out[i + 4] = a[i + 4].trailing_zeros() as u8;
    out[i + 5] = a[i + 5].trailing_zeros() as u8;
    out[i + 6] = a[i + 6].trailing_zeros() as u8;
    out[i + 7] = a[i + 7].trailing_zeros() as u8;
    out[i + 8] = a[i + 8].trailing_zeros() as u8;
    out[i + 9] = a[i + 9].trailing_zeros() as u8;
    out[i + 10] = a[i + 10].trailing_zeros() as u8;
    out[i + 11] = a[i + 11].trailing_zeros() as u8;
    out[i + 12] = a[i + 12].trailing_zeros() as u8;
    out[i + 13] = a[i + 13].trailing_zeros() as u8;
    out[i + 14] = a[i + 14].trailing_zeros() as u8;
    out[i + 15] = a[i + 15].trailing_zeros() as u8;
    out[i + 16] = a[i + 16].trailing_zeros() as u8;
    out[i + 17] = a[i + 17].trailing_zeros() as u8;
    out[i + 18] = a[i + 18].trailing_zeros() as u8;
    out[i + 19] = a[i + 19].trailing_zeros() as u8;
    out[i + 20] = a[i + 20].trailing_zeros() as u8;
    out[i + 21] = a[i + 21].trailing_zeros() as u8;
    out[i + 22] = a[i + 22].trailing_zeros() as u8;
    out[i + 23] = a[i + 23].trailing_zeros() as u8;
    out[i + 24] = a[i + 24].trailing_zeros() as u8;
    out[i + 25] = a[i + 25].trailing_zeros() as u8;
    out[i + 26] = a[i + 26].trailing_zeros() as u8;
    out[i + 27] = a[i + 27].trailing_zeros() as u8;
    out[i + 28] = a[i + 28].trailing_zeros() as u8;
    out[i + 29] = a[i + 29].trailing_zeros() as u8;
    out[i + 30] = a[i + 30].trailing_zeros() as u8;
    out[i + 31] = a[i + 31].trailing_zeros() as u8;
}

fn lanes32_trailing_zeros_u8(a: &[u8], out: &mut [u8]) {
    for block in 0..out.len() / 32 {
        lanes32_trailing_zeros_u8_at(a, out, block * 32);
    }
}

fn lanes2_abs_f64_at(a: &[f64], out: &mut [f64], i: usize) {
    out[i] = a[i].abs();
    out[i + 1] = a[i + 1].abs();
}

fn lanes2_abs_f64(a: &[f64], out: &mut [f64]) {
    for block in 0..out.len() / 2 {
        lanes2_abs_f64_at(a, out, block * 2);
    }
}

fn lanes_f64_to_f64(rounds: usize, n: usize, apply: fn(&[f64], &mut [f64])) -> (u128, u64) {
    let a = samples_f64(n, 37, 0);
    let mut out = vec![0.0f64; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_f64(&out, 14695981039346656037),
    )
}

fn lanes4_abs_f64_at(a: &[f64], out: &mut [f64], i: usize) {
    out[i] = a[i].abs();
    out[i + 1] = a[i + 1].abs();
    out[i + 2] = a[i + 2].abs();
    out[i + 3] = a[i + 3].abs();
}

fn lanes4_abs_f64(a: &[f64], out: &mut [f64]) {
    for block in 0..out.len() / 4 {
        lanes4_abs_f64_at(a, out, block * 4);
    }
}

fn lanes8_abs_f64_at(a: &[f64], out: &mut [f64], i: usize) {
    out[i] = a[i].abs();
    out[i + 1] = a[i + 1].abs();
    out[i + 2] = a[i + 2].abs();
    out[i + 3] = a[i + 3].abs();
    out[i + 4] = a[i + 4].abs();
    out[i + 5] = a[i + 5].abs();
    out[i + 6] = a[i + 6].abs();
    out[i + 7] = a[i + 7].abs();
}

fn lanes8_abs_f64(a: &[f64], out: &mut [f64]) {
    for block in 0..out.len() / 8 {
        lanes8_abs_f64_at(a, out, block * 8);
    }
}

fn lanes8_abs_f32_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i].abs();
    out[i + 1] = a[i + 1].abs();
    out[i + 2] = a[i + 2].abs();
    out[i + 3] = a[i + 3].abs();
    out[i + 4] = a[i + 4].abs();
    out[i + 5] = a[i + 5].abs();
    out[i + 6] = a[i + 6].abs();
    out[i + 7] = a[i + 7].abs();
}

fn lanes8_abs_f32(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 8 {
        lanes8_abs_f32_at(a, out, block * 8);
    }
}

fn lanes_f32_to_f32(rounds: usize, n: usize, apply: fn(&[f32], &mut [f32])) -> (u128, u64) {
    let a = samples_f32(n, 37, 0);
    let mut out = vec![0.0f32; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_f32(&out, 14695981039346656037),
    )
}

fn lanes16_abs_f32_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i].abs();
    out[i + 1] = a[i + 1].abs();
    out[i + 2] = a[i + 2].abs();
    out[i + 3] = a[i + 3].abs();
    out[i + 4] = a[i + 4].abs();
    out[i + 5] = a[i + 5].abs();
    out[i + 6] = a[i + 6].abs();
    out[i + 7] = a[i + 7].abs();
    out[i + 8] = a[i + 8].abs();
    out[i + 9] = a[i + 9].abs();
    out[i + 10] = a[i + 10].abs();
    out[i + 11] = a[i + 11].abs();
    out[i + 12] = a[i + 12].abs();
    out[i + 13] = a[i + 13].abs();
    out[i + 14] = a[i + 14].abs();
    out[i + 15] = a[i + 15].abs();
}

fn lanes16_abs_f32(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 16 {
        lanes16_abs_f32_at(a, out, block * 16);
    }
}

fn lanes8_fptosi_f64_to_i64_at(a: &[f64], out: &mut [i64], i: usize) {
    out[i] = a[i] as i64;
    out[i + 1] = a[i + 1] as i64;
    out[i + 2] = a[i + 2] as i64;
    out[i + 3] = a[i + 3] as i64;
    out[i + 4] = a[i + 4] as i64;
    out[i + 5] = a[i + 5] as i64;
    out[i + 6] = a[i + 6] as i64;
    out[i + 7] = a[i + 7] as i64;
}

fn lanes8_fptosi_f64_to_i64(a: &[f64], out: &mut [i64]) {
    for block in 0..out.len() / 8 {
        lanes8_fptosi_f64_to_i64_at(a, out, block * 8);
    }
}

fn lanes_f64_to_i64(rounds: usize, n: usize, apply: fn(&[f64], &mut [i64])) -> (u128, u64) {
    let mut a = samples_f64(n, 37, 0);
    for x in &mut a {
        *x *= 200.0;
    }
    let mut out = vec![0i64; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_i64(&out, 14695981039346656037),
    )
}

fn lanes8_fptosi_f64_to_i32_at(a: &[f64], out: &mut [i32], i: usize) {
    out[i] = a[i] as i32;
    out[i + 1] = a[i + 1] as i32;
    out[i + 2] = a[i + 2] as i32;
    out[i + 3] = a[i + 3] as i32;
    out[i + 4] = a[i + 4] as i32;
    out[i + 5] = a[i + 5] as i32;
    out[i + 6] = a[i + 6] as i32;
    out[i + 7] = a[i + 7] as i32;
}

fn lanes8_fptosi_f64_to_i32(a: &[f64], out: &mut [i32]) {
    for block in 0..out.len() / 8 {
        lanes8_fptosi_f64_to_i32_at(a, out, block * 8);
    }
}

fn lanes_f64_to_i32(rounds: usize, n: usize, apply: fn(&[f64], &mut [i32])) -> (u128, u64) {
    let mut a = samples_f64(n, 37, 0);
    for x in &mut a {
        *x *= 200.0;
    }
    let mut out = vec![0i32; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_i32(&out, 14695981039346656037),
    )
}

fn lanes8_fptosi_f64_to_i16_at(a: &[f64], out: &mut [i16], i: usize) {
    out[i] = a[i] as i16;
    out[i + 1] = a[i + 1] as i16;
    out[i + 2] = a[i + 2] as i16;
    out[i + 3] = a[i + 3] as i16;
    out[i + 4] = a[i + 4] as i16;
    out[i + 5] = a[i + 5] as i16;
    out[i + 6] = a[i + 6] as i16;
    out[i + 7] = a[i + 7] as i16;
}

fn lanes8_fptosi_f64_to_i16(a: &[f64], out: &mut [i16]) {
    for block in 0..out.len() / 8 {
        lanes8_fptosi_f64_to_i16_at(a, out, block * 8);
    }
}

fn lanes_f64_to_i16(rounds: usize, n: usize, apply: fn(&[f64], &mut [i16])) -> (u128, u64) {
    let mut a = samples_f64(n, 37, 0);
    for x in &mut a {
        *x *= 200.0;
    }
    let mut out = vec![0i16; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_i16(&out, 14695981039346656037),
    )
}

fn lanes8_fptosi_f64_to_i8_at(a: &[f64], out: &mut [i8], i: usize) {
    out[i] = a[i] as i8;
    out[i + 1] = a[i + 1] as i8;
    out[i + 2] = a[i + 2] as i8;
    out[i + 3] = a[i + 3] as i8;
    out[i + 4] = a[i + 4] as i8;
    out[i + 5] = a[i + 5] as i8;
    out[i + 6] = a[i + 6] as i8;
    out[i + 7] = a[i + 7] as i8;
}

fn lanes8_fptosi_f64_to_i8(a: &[f64], out: &mut [i8]) {
    for block in 0..out.len() / 8 {
        lanes8_fptosi_f64_to_i8_at(a, out, block * 8);
    }
}

fn lanes_f64_to_i8(rounds: usize, n: usize, apply: fn(&[f64], &mut [i8])) -> (u128, u64) {
    let mut a = samples_f64(n, 37, 0);
    for x in &mut a {
        *x *= 200.0;
    }
    let mut out = vec![0i8; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_i8(&out, 14695981039346656037),
    )
}

fn lanes8_fptosi_f32_to_i64_at(a: &[f32], out: &mut [i64], i: usize) {
    out[i] = a[i] as i64;
    out[i + 1] = a[i + 1] as i64;
    out[i + 2] = a[i + 2] as i64;
    out[i + 3] = a[i + 3] as i64;
    out[i + 4] = a[i + 4] as i64;
    out[i + 5] = a[i + 5] as i64;
    out[i + 6] = a[i + 6] as i64;
    out[i + 7] = a[i + 7] as i64;
}

fn lanes8_fptosi_f32_to_i64(a: &[f32], out: &mut [i64]) {
    for block in 0..out.len() / 8 {
        lanes8_fptosi_f32_to_i64_at(a, out, block * 8);
    }
}

fn lanes_f32_to_i64(rounds: usize, n: usize, apply: fn(&[f32], &mut [i64])) -> (u128, u64) {
    let mut a = samples_f32(n, 37, 0);
    for x in &mut a {
        *x *= 200.0;
    }
    let mut out = vec![0i64; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_i64(&out, 14695981039346656037),
    )
}

fn lanes8_fptosi_f32_to_i32_at(a: &[f32], out: &mut [i32], i: usize) {
    out[i] = a[i] as i32;
    out[i + 1] = a[i + 1] as i32;
    out[i + 2] = a[i + 2] as i32;
    out[i + 3] = a[i + 3] as i32;
    out[i + 4] = a[i + 4] as i32;
    out[i + 5] = a[i + 5] as i32;
    out[i + 6] = a[i + 6] as i32;
    out[i + 7] = a[i + 7] as i32;
}

fn lanes8_fptosi_f32_to_i32(a: &[f32], out: &mut [i32]) {
    for block in 0..out.len() / 8 {
        lanes8_fptosi_f32_to_i32_at(a, out, block * 8);
    }
}

fn lanes_f32_to_i32(rounds: usize, n: usize, apply: fn(&[f32], &mut [i32])) -> (u128, u64) {
    let mut a = samples_f32(n, 37, 0);
    for x in &mut a {
        *x *= 200.0;
    }
    let mut out = vec![0i32; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_i32(&out, 14695981039346656037),
    )
}

fn lanes8_fptosi_f32_to_i16_at(a: &[f32], out: &mut [i16], i: usize) {
    out[i] = a[i] as i16;
    out[i + 1] = a[i + 1] as i16;
    out[i + 2] = a[i + 2] as i16;
    out[i + 3] = a[i + 3] as i16;
    out[i + 4] = a[i + 4] as i16;
    out[i + 5] = a[i + 5] as i16;
    out[i + 6] = a[i + 6] as i16;
    out[i + 7] = a[i + 7] as i16;
}

fn lanes8_fptosi_f32_to_i16(a: &[f32], out: &mut [i16]) {
    for block in 0..out.len() / 8 {
        lanes8_fptosi_f32_to_i16_at(a, out, block * 8);
    }
}

fn lanes_f32_to_i16(rounds: usize, n: usize, apply: fn(&[f32], &mut [i16])) -> (u128, u64) {
    let mut a = samples_f32(n, 37, 0);
    for x in &mut a {
        *x *= 200.0;
    }
    let mut out = vec![0i16; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_i16(&out, 14695981039346656037),
    )
}

fn lanes8_fptosi_f32_to_i8_at(a: &[f32], out: &mut [i8], i: usize) {
    out[i] = a[i] as i8;
    out[i + 1] = a[i + 1] as i8;
    out[i + 2] = a[i + 2] as i8;
    out[i + 3] = a[i + 3] as i8;
    out[i + 4] = a[i + 4] as i8;
    out[i + 5] = a[i + 5] as i8;
    out[i + 6] = a[i + 6] as i8;
    out[i + 7] = a[i + 7] as i8;
}

fn lanes8_fptosi_f32_to_i8(a: &[f32], out: &mut [i8]) {
    for block in 0..out.len() / 8 {
        lanes8_fptosi_f32_to_i8_at(a, out, block * 8);
    }
}

fn lanes_f32_to_i8(rounds: usize, n: usize, apply: fn(&[f32], &mut [i8])) -> (u128, u64) {
    let mut a = samples_f32(n, 37, 0);
    for x in &mut a {
        *x *= 200.0;
    }
    let mut out = vec![0i8; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_i8(&out, 14695981039346656037),
    )
}

fn lanes4_fptosi_f64_to_i32_at(a: &[f64], out: &mut [i32], i: usize) {
    out[i] = a[i] as i32;
    out[i + 1] = a[i + 1] as i32;
    out[i + 2] = a[i + 2] as i32;
    out[i + 3] = a[i + 3] as i32;
}

fn lanes4_fptosi_f64_to_i32(a: &[f64], out: &mut [i32]) {
    for block in 0..out.len() / 4 {
        lanes4_fptosi_f64_to_i32_at(a, out, block * 4);
    }
}

fn lanes4_fptosi_f32_to_i32_at(a: &[f32], out: &mut [i32], i: usize) {
    out[i] = a[i] as i32;
    out[i + 1] = a[i + 1] as i32;
    out[i + 2] = a[i + 2] as i32;
    out[i + 3] = a[i + 3] as i32;
}

fn lanes4_fptosi_f32_to_i32(a: &[f32], out: &mut [i32]) {
    for block in 0..out.len() / 4 {
        lanes4_fptosi_f32_to_i32_at(a, out, block * 4);
    }
}

fn lanes8_fptoui_f64_to_u64_at(a: &[f64], out: &mut [u64], i: usize) {
    out[i] = a[i] as u64;
    out[i + 1] = a[i + 1] as u64;
    out[i + 2] = a[i + 2] as u64;
    out[i + 3] = a[i + 3] as u64;
    out[i + 4] = a[i + 4] as u64;
    out[i + 5] = a[i + 5] as u64;
    out[i + 6] = a[i + 6] as u64;
    out[i + 7] = a[i + 7] as u64;
}

fn lanes8_fptoui_f64_to_u64(a: &[f64], out: &mut [u64]) {
    for block in 0..out.len() / 8 {
        lanes8_fptoui_f64_to_u64_at(a, out, block * 8);
    }
}

fn lanes_f64_to_u64(rounds: usize, n: usize, apply: fn(&[f64], &mut [u64])) -> (u128, u64) {
    let mut a = samples_f64(n, 37, 0);
    for x in &mut a {
        *x *= 200.0;
    }
    let mut out = vec![0u64; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_u64(&out, 14695981039346656037),
    )
}

fn lanes8_fptoui_f64_to_u32_at(a: &[f64], out: &mut [u32], i: usize) {
    out[i] = a[i] as u32;
    out[i + 1] = a[i + 1] as u32;
    out[i + 2] = a[i + 2] as u32;
    out[i + 3] = a[i + 3] as u32;
    out[i + 4] = a[i + 4] as u32;
    out[i + 5] = a[i + 5] as u32;
    out[i + 6] = a[i + 6] as u32;
    out[i + 7] = a[i + 7] as u32;
}

fn lanes8_fptoui_f64_to_u32(a: &[f64], out: &mut [u32]) {
    for block in 0..out.len() / 8 {
        lanes8_fptoui_f64_to_u32_at(a, out, block * 8);
    }
}

fn lanes_f64_to_u32(rounds: usize, n: usize, apply: fn(&[f64], &mut [u32])) -> (u128, u64) {
    let mut a = samples_f64(n, 37, 0);
    for x in &mut a {
        *x *= 200.0;
    }
    let mut out = vec![0u32; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_u32(&out, 14695981039346656037),
    )
}

fn lanes8_fptoui_f64_to_u16_at(a: &[f64], out: &mut [u16], i: usize) {
    out[i] = a[i] as u16;
    out[i + 1] = a[i + 1] as u16;
    out[i + 2] = a[i + 2] as u16;
    out[i + 3] = a[i + 3] as u16;
    out[i + 4] = a[i + 4] as u16;
    out[i + 5] = a[i + 5] as u16;
    out[i + 6] = a[i + 6] as u16;
    out[i + 7] = a[i + 7] as u16;
}

fn lanes8_fptoui_f64_to_u16(a: &[f64], out: &mut [u16]) {
    for block in 0..out.len() / 8 {
        lanes8_fptoui_f64_to_u16_at(a, out, block * 8);
    }
}

fn lanes_f64_to_u16(rounds: usize, n: usize, apply: fn(&[f64], &mut [u16])) -> (u128, u64) {
    let mut a = samples_f64(n, 37, 0);
    for x in &mut a {
        *x *= 200.0;
    }
    let mut out = vec![0u16; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_u16(&out, 14695981039346656037),
    )
}

fn lanes8_fptoui_f64_to_u8_at(a: &[f64], out: &mut [u8], i: usize) {
    out[i] = a[i] as u8;
    out[i + 1] = a[i + 1] as u8;
    out[i + 2] = a[i + 2] as u8;
    out[i + 3] = a[i + 3] as u8;
    out[i + 4] = a[i + 4] as u8;
    out[i + 5] = a[i + 5] as u8;
    out[i + 6] = a[i + 6] as u8;
    out[i + 7] = a[i + 7] as u8;
}

fn lanes8_fptoui_f64_to_u8(a: &[f64], out: &mut [u8]) {
    for block in 0..out.len() / 8 {
        lanes8_fptoui_f64_to_u8_at(a, out, block * 8);
    }
}

fn lanes_f64_to_u8(rounds: usize, n: usize, apply: fn(&[f64], &mut [u8])) -> (u128, u64) {
    let mut a = samples_f64(n, 37, 0);
    for x in &mut a {
        *x *= 200.0;
    }
    let mut out = vec![0u8; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_u8(&out, 14695981039346656037),
    )
}

fn lanes8_fptoui_f32_to_u64_at(a: &[f32], out: &mut [u64], i: usize) {
    out[i] = a[i] as u64;
    out[i + 1] = a[i + 1] as u64;
    out[i + 2] = a[i + 2] as u64;
    out[i + 3] = a[i + 3] as u64;
    out[i + 4] = a[i + 4] as u64;
    out[i + 5] = a[i + 5] as u64;
    out[i + 6] = a[i + 6] as u64;
    out[i + 7] = a[i + 7] as u64;
}

fn lanes8_fptoui_f32_to_u64(a: &[f32], out: &mut [u64]) {
    for block in 0..out.len() / 8 {
        lanes8_fptoui_f32_to_u64_at(a, out, block * 8);
    }
}

fn lanes_f32_to_u64(rounds: usize, n: usize, apply: fn(&[f32], &mut [u64])) -> (u128, u64) {
    let mut a = samples_f32(n, 37, 0);
    for x in &mut a {
        *x *= 200.0;
    }
    let mut out = vec![0u64; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_u64(&out, 14695981039346656037),
    )
}

fn lanes8_fptoui_f32_to_u32_at(a: &[f32], out: &mut [u32], i: usize) {
    out[i] = a[i] as u32;
    out[i + 1] = a[i + 1] as u32;
    out[i + 2] = a[i + 2] as u32;
    out[i + 3] = a[i + 3] as u32;
    out[i + 4] = a[i + 4] as u32;
    out[i + 5] = a[i + 5] as u32;
    out[i + 6] = a[i + 6] as u32;
    out[i + 7] = a[i + 7] as u32;
}

fn lanes8_fptoui_f32_to_u32(a: &[f32], out: &mut [u32]) {
    for block in 0..out.len() / 8 {
        lanes8_fptoui_f32_to_u32_at(a, out, block * 8);
    }
}

fn lanes_f32_to_u32(rounds: usize, n: usize, apply: fn(&[f32], &mut [u32])) -> (u128, u64) {
    let mut a = samples_f32(n, 37, 0);
    for x in &mut a {
        *x *= 200.0;
    }
    let mut out = vec![0u32; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_u32(&out, 14695981039346656037),
    )
}

fn lanes8_fptoui_f32_to_u16_at(a: &[f32], out: &mut [u16], i: usize) {
    out[i] = a[i] as u16;
    out[i + 1] = a[i + 1] as u16;
    out[i + 2] = a[i + 2] as u16;
    out[i + 3] = a[i + 3] as u16;
    out[i + 4] = a[i + 4] as u16;
    out[i + 5] = a[i + 5] as u16;
    out[i + 6] = a[i + 6] as u16;
    out[i + 7] = a[i + 7] as u16;
}

fn lanes8_fptoui_f32_to_u16(a: &[f32], out: &mut [u16]) {
    for block in 0..out.len() / 8 {
        lanes8_fptoui_f32_to_u16_at(a, out, block * 8);
    }
}

fn lanes_f32_to_u16(rounds: usize, n: usize, apply: fn(&[f32], &mut [u16])) -> (u128, u64) {
    let mut a = samples_f32(n, 37, 0);
    for x in &mut a {
        *x *= 200.0;
    }
    let mut out = vec![0u16; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_u16(&out, 14695981039346656037),
    )
}

fn lanes8_fptoui_f32_to_u8_at(a: &[f32], out: &mut [u8], i: usize) {
    out[i] = a[i] as u8;
    out[i + 1] = a[i + 1] as u8;
    out[i + 2] = a[i + 2] as u8;
    out[i + 3] = a[i + 3] as u8;
    out[i + 4] = a[i + 4] as u8;
    out[i + 5] = a[i + 5] as u8;
    out[i + 6] = a[i + 6] as u8;
    out[i + 7] = a[i + 7] as u8;
}

fn lanes8_fptoui_f32_to_u8(a: &[f32], out: &mut [u8]) {
    for block in 0..out.len() / 8 {
        lanes8_fptoui_f32_to_u8_at(a, out, block * 8);
    }
}

fn lanes_f32_to_u8(rounds: usize, n: usize, apply: fn(&[f32], &mut [u8])) -> (u128, u64) {
    let mut a = samples_f32(n, 37, 0);
    for x in &mut a {
        *x *= 200.0;
    }
    let mut out = vec![0u8; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_u8(&out, 14695981039346656037),
    )
}

fn lanes2_ceil_f64_at(a: &[f64], out: &mut [f64], i: usize) {
    out[i] = a[i].ceil();
    out[i + 1] = a[i + 1].ceil();
}

fn lanes2_ceil_f64(a: &[f64], out: &mut [f64]) {
    for block in 0..out.len() / 2 {
        lanes2_ceil_f64_at(a, out, block * 2);
    }
}

fn lanes4_ceil_f64_at(a: &[f64], out: &mut [f64], i: usize) {
    out[i] = a[i].ceil();
    out[i + 1] = a[i + 1].ceil();
    out[i + 2] = a[i + 2].ceil();
    out[i + 3] = a[i + 3].ceil();
}

fn lanes4_ceil_f64(a: &[f64], out: &mut [f64]) {
    for block in 0..out.len() / 4 {
        lanes4_ceil_f64_at(a, out, block * 4);
    }
}

fn lanes8_ceil_f64_at(a: &[f64], out: &mut [f64], i: usize) {
    out[i] = a[i].ceil();
    out[i + 1] = a[i + 1].ceil();
    out[i + 2] = a[i + 2].ceil();
    out[i + 3] = a[i + 3].ceil();
    out[i + 4] = a[i + 4].ceil();
    out[i + 5] = a[i + 5].ceil();
    out[i + 6] = a[i + 6].ceil();
    out[i + 7] = a[i + 7].ceil();
}

fn lanes8_ceil_f64(a: &[f64], out: &mut [f64]) {
    for block in 0..out.len() / 8 {
        lanes8_ceil_f64_at(a, out, block * 8);
    }
}

fn lanes2_floor_f64_at(a: &[f64], out: &mut [f64], i: usize) {
    out[i] = a[i].floor();
    out[i + 1] = a[i + 1].floor();
}

fn lanes2_floor_f64(a: &[f64], out: &mut [f64]) {
    for block in 0..out.len() / 2 {
        lanes2_floor_f64_at(a, out, block * 2);
    }
}

fn lanes4_floor_f64_at(a: &[f64], out: &mut [f64], i: usize) {
    out[i] = a[i].floor();
    out[i + 1] = a[i + 1].floor();
    out[i + 2] = a[i + 2].floor();
    out[i + 3] = a[i + 3].floor();
}

fn lanes4_floor_f64(a: &[f64], out: &mut [f64]) {
    for block in 0..out.len() / 4 {
        lanes4_floor_f64_at(a, out, block * 4);
    }
}

fn lanes8_floor_f64_at(a: &[f64], out: &mut [f64], i: usize) {
    out[i] = a[i].floor();
    out[i + 1] = a[i + 1].floor();
    out[i + 2] = a[i + 2].floor();
    out[i + 3] = a[i + 3].floor();
    out[i + 4] = a[i + 4].floor();
    out[i + 5] = a[i + 5].floor();
    out[i + 6] = a[i + 6].floor();
    out[i + 7] = a[i + 7].floor();
}

fn lanes8_floor_f64(a: &[f64], out: &mut [f64]) {
    for block in 0..out.len() / 8 {
        lanes8_floor_f64_at(a, out, block * 8);
    }
}

fn lanes2_round_even_f64_at(a: &[f64], out: &mut [f64], i: usize) {
    out[i] = a[i].round_ties_even();
    out[i + 1] = a[i + 1].round_ties_even();
}

fn lanes2_round_even_f64(a: &[f64], out: &mut [f64]) {
    for block in 0..out.len() / 2 {
        lanes2_round_even_f64_at(a, out, block * 2);
    }
}

fn lanes4_round_even_f64_at(a: &[f64], out: &mut [f64], i: usize) {
    out[i] = a[i].round_ties_even();
    out[i + 1] = a[i + 1].round_ties_even();
    out[i + 2] = a[i + 2].round_ties_even();
    out[i + 3] = a[i + 3].round_ties_even();
}

fn lanes4_round_even_f64(a: &[f64], out: &mut [f64]) {
    for block in 0..out.len() / 4 {
        lanes4_round_even_f64_at(a, out, block * 4);
    }
}

fn lanes8_round_even_f64_at(a: &[f64], out: &mut [f64], i: usize) {
    out[i] = a[i].round_ties_even();
    out[i + 1] = a[i + 1].round_ties_even();
    out[i + 2] = a[i + 2].round_ties_even();
    out[i + 3] = a[i + 3].round_ties_even();
    out[i + 4] = a[i + 4].round_ties_even();
    out[i + 5] = a[i + 5].round_ties_even();
    out[i + 6] = a[i + 6].round_ties_even();
    out[i + 7] = a[i + 7].round_ties_even();
}

fn lanes8_round_even_f64(a: &[f64], out: &mut [f64]) {
    for block in 0..out.len() / 8 {
        lanes8_round_even_f64_at(a, out, block * 8);
    }
}

fn lanes2_trunc_f64_at(a: &[f64], out: &mut [f64], i: usize) {
    out[i] = a[i].trunc();
    out[i + 1] = a[i + 1].trunc();
}

fn lanes2_trunc_f64(a: &[f64], out: &mut [f64]) {
    for block in 0..out.len() / 2 {
        lanes2_trunc_f64_at(a, out, block * 2);
    }
}

fn lanes4_trunc_f64_at(a: &[f64], out: &mut [f64], i: usize) {
    out[i] = a[i].trunc();
    out[i + 1] = a[i + 1].trunc();
    out[i + 2] = a[i + 2].trunc();
    out[i + 3] = a[i + 3].trunc();
}

fn lanes4_trunc_f64(a: &[f64], out: &mut [f64]) {
    for block in 0..out.len() / 4 {
        lanes4_trunc_f64_at(a, out, block * 4);
    }
}

fn lanes8_trunc_f64_at(a: &[f64], out: &mut [f64], i: usize) {
    out[i] = a[i].trunc();
    out[i + 1] = a[i + 1].trunc();
    out[i + 2] = a[i + 2].trunc();
    out[i + 3] = a[i + 3].trunc();
    out[i + 4] = a[i + 4].trunc();
    out[i + 5] = a[i + 5].trunc();
    out[i + 6] = a[i + 6].trunc();
    out[i + 7] = a[i + 7].trunc();
}

fn lanes8_trunc_f64(a: &[f64], out: &mut [f64]) {
    for block in 0..out.len() / 8 {
        lanes8_trunc_f64_at(a, out, block * 8);
    }
}

fn lanes8_ceil_f32_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i].ceil();
    out[i + 1] = a[i + 1].ceil();
    out[i + 2] = a[i + 2].ceil();
    out[i + 3] = a[i + 3].ceil();
    out[i + 4] = a[i + 4].ceil();
    out[i + 5] = a[i + 5].ceil();
    out[i + 6] = a[i + 6].ceil();
    out[i + 7] = a[i + 7].ceil();
}

fn lanes8_ceil_f32(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 8 {
        lanes8_ceil_f32_at(a, out, block * 8);
    }
}

fn lanes16_ceil_f32_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i].ceil();
    out[i + 1] = a[i + 1].ceil();
    out[i + 2] = a[i + 2].ceil();
    out[i + 3] = a[i + 3].ceil();
    out[i + 4] = a[i + 4].ceil();
    out[i + 5] = a[i + 5].ceil();
    out[i + 6] = a[i + 6].ceil();
    out[i + 7] = a[i + 7].ceil();
    out[i + 8] = a[i + 8].ceil();
    out[i + 9] = a[i + 9].ceil();
    out[i + 10] = a[i + 10].ceil();
    out[i + 11] = a[i + 11].ceil();
    out[i + 12] = a[i + 12].ceil();
    out[i + 13] = a[i + 13].ceil();
    out[i + 14] = a[i + 14].ceil();
    out[i + 15] = a[i + 15].ceil();
}

fn lanes16_ceil_f32(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 16 {
        lanes16_ceil_f32_at(a, out, block * 16);
    }
}

fn lanes8_floor_f32_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i].floor();
    out[i + 1] = a[i + 1].floor();
    out[i + 2] = a[i + 2].floor();
    out[i + 3] = a[i + 3].floor();
    out[i + 4] = a[i + 4].floor();
    out[i + 5] = a[i + 5].floor();
    out[i + 6] = a[i + 6].floor();
    out[i + 7] = a[i + 7].floor();
}

fn lanes8_floor_f32(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 8 {
        lanes8_floor_f32_at(a, out, block * 8);
    }
}

fn lanes16_floor_f32_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i].floor();
    out[i + 1] = a[i + 1].floor();
    out[i + 2] = a[i + 2].floor();
    out[i + 3] = a[i + 3].floor();
    out[i + 4] = a[i + 4].floor();
    out[i + 5] = a[i + 5].floor();
    out[i + 6] = a[i + 6].floor();
    out[i + 7] = a[i + 7].floor();
    out[i + 8] = a[i + 8].floor();
    out[i + 9] = a[i + 9].floor();
    out[i + 10] = a[i + 10].floor();
    out[i + 11] = a[i + 11].floor();
    out[i + 12] = a[i + 12].floor();
    out[i + 13] = a[i + 13].floor();
    out[i + 14] = a[i + 14].floor();
    out[i + 15] = a[i + 15].floor();
}

fn lanes16_floor_f32(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 16 {
        lanes16_floor_f32_at(a, out, block * 16);
    }
}

fn lanes4_round_even_f32_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i].round_ties_even();
    out[i + 1] = a[i + 1].round_ties_even();
    out[i + 2] = a[i + 2].round_ties_even();
    out[i + 3] = a[i + 3].round_ties_even();
}

fn lanes4_round_even_f32(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        lanes4_round_even_f32_at(a, out, block * 4);
    }
}

fn lanes8_round_even_f32_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i].round_ties_even();
    out[i + 1] = a[i + 1].round_ties_even();
    out[i + 2] = a[i + 2].round_ties_even();
    out[i + 3] = a[i + 3].round_ties_even();
    out[i + 4] = a[i + 4].round_ties_even();
    out[i + 5] = a[i + 5].round_ties_even();
    out[i + 6] = a[i + 6].round_ties_even();
    out[i + 7] = a[i + 7].round_ties_even();
}

fn lanes8_round_even_f32(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 8 {
        lanes8_round_even_f32_at(a, out, block * 8);
    }
}

fn lanes16_round_even_f32_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i].round_ties_even();
    out[i + 1] = a[i + 1].round_ties_even();
    out[i + 2] = a[i + 2].round_ties_even();
    out[i + 3] = a[i + 3].round_ties_even();
    out[i + 4] = a[i + 4].round_ties_even();
    out[i + 5] = a[i + 5].round_ties_even();
    out[i + 6] = a[i + 6].round_ties_even();
    out[i + 7] = a[i + 7].round_ties_even();
    out[i + 8] = a[i + 8].round_ties_even();
    out[i + 9] = a[i + 9].round_ties_even();
    out[i + 10] = a[i + 10].round_ties_even();
    out[i + 11] = a[i + 11].round_ties_even();
    out[i + 12] = a[i + 12].round_ties_even();
    out[i + 13] = a[i + 13].round_ties_even();
    out[i + 14] = a[i + 14].round_ties_even();
    out[i + 15] = a[i + 15].round_ties_even();
}

fn lanes16_round_even_f32(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 16 {
        lanes16_round_even_f32_at(a, out, block * 16);
    }
}

fn lanes4_trunc_f32_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i].trunc();
    out[i + 1] = a[i + 1].trunc();
    out[i + 2] = a[i + 2].trunc();
    out[i + 3] = a[i + 3].trunc();
}

fn lanes4_trunc_f32(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        lanes4_trunc_f32_at(a, out, block * 4);
    }
}

fn lanes8_trunc_f32_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i].trunc();
    out[i + 1] = a[i + 1].trunc();
    out[i + 2] = a[i + 2].trunc();
    out[i + 3] = a[i + 3].trunc();
    out[i + 4] = a[i + 4].trunc();
    out[i + 5] = a[i + 5].trunc();
    out[i + 6] = a[i + 6].trunc();
    out[i + 7] = a[i + 7].trunc();
}

fn lanes8_trunc_f32(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 8 {
        lanes8_trunc_f32_at(a, out, block * 8);
    }
}

fn lanes16_trunc_f32_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i].trunc();
    out[i + 1] = a[i + 1].trunc();
    out[i + 2] = a[i + 2].trunc();
    out[i + 3] = a[i + 3].trunc();
    out[i + 4] = a[i + 4].trunc();
    out[i + 5] = a[i + 5].trunc();
    out[i + 6] = a[i + 6].trunc();
    out[i + 7] = a[i + 7].trunc();
    out[i + 8] = a[i + 8].trunc();
    out[i + 9] = a[i + 9].trunc();
    out[i + 10] = a[i + 10].trunc();
    out[i + 11] = a[i + 11].trunc();
    out[i + 12] = a[i + 12].trunc();
    out[i + 13] = a[i + 13].trunc();
    out[i + 14] = a[i + 14].trunc();
    out[i + 15] = a[i + 15].trunc();
}

fn lanes16_trunc_f32(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 16 {
        lanes16_trunc_f32_at(a, out, block * 16);
    }
}

fn lanes2_sitofp_i64_to_f64_at(a: &[i64], out: &mut [f64], i: usize) {
    out[i] = a[i] as f64;
    out[i + 1] = a[i + 1] as f64;
}

fn lanes2_sitofp_i64_to_f64(a: &[i64], out: &mut [f64]) {
    for block in 0..out.len() / 2 {
        lanes2_sitofp_i64_to_f64_at(a, out, block * 2);
    }
}

fn lanes_i64_to_f64(rounds: usize, n: usize, apply: fn(&[i64], &mut [f64])) -> (u128, u64) {
    let mut state = 37u64;
    let a: Vec<i64> = (0..n)
        .map(|_| {
            state = next(state);
            (state) as i64
        })
        .collect();
    let mut out = vec![0.0f64; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_f64(&out, 14695981039346656037),
    )
}

fn lanes4_sitofp_i64_to_f64_at(a: &[i64], out: &mut [f64], i: usize) {
    out[i] = a[i] as f64;
    out[i + 1] = a[i + 1] as f64;
    out[i + 2] = a[i + 2] as f64;
    out[i + 3] = a[i + 3] as f64;
}

fn lanes4_sitofp_i64_to_f64(a: &[i64], out: &mut [f64]) {
    for block in 0..out.len() / 4 {
        lanes4_sitofp_i64_to_f64_at(a, out, block * 4);
    }
}

fn lanes8_sitofp_i64_to_f64_at(a: &[i64], out: &mut [f64], i: usize) {
    out[i] = a[i] as f64;
    out[i + 1] = a[i + 1] as f64;
    out[i + 2] = a[i + 2] as f64;
    out[i + 3] = a[i + 3] as f64;
    out[i + 4] = a[i + 4] as f64;
    out[i + 5] = a[i + 5] as f64;
    out[i + 6] = a[i + 6] as f64;
    out[i + 7] = a[i + 7] as f64;
}

fn lanes8_sitofp_i64_to_f64(a: &[i64], out: &mut [f64]) {
    for block in 0..out.len() / 8 {
        lanes8_sitofp_i64_to_f64_at(a, out, block * 8);
    }
}

fn lanes2_sitofp_i32_to_f64_at(a: &[i32], out: &mut [f64], i: usize) {
    out[i] = a[i] as f64;
    out[i + 1] = a[i + 1] as f64;
}

fn lanes2_sitofp_i32_to_f64(a: &[i32], out: &mut [f64]) {
    for block in 0..out.len() / 2 {
        lanes2_sitofp_i32_to_f64_at(a, out, block * 2);
    }
}

fn lanes_i32_to_f64(rounds: usize, n: usize, apply: fn(&[i32], &mut [f64])) -> (u128, u64) {
    let mut state = 37u64;
    let a: Vec<i32> = (0..n)
        .map(|_| {
            state = next(state);
            (state) as i32
        })
        .collect();
    let mut out = vec![0.0f64; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_f64(&out, 14695981039346656037),
    )
}

fn lanes4_sitofp_i32_to_f64_at(a: &[i32], out: &mut [f64], i: usize) {
    out[i] = a[i] as f64;
    out[i + 1] = a[i + 1] as f64;
    out[i + 2] = a[i + 2] as f64;
    out[i + 3] = a[i + 3] as f64;
}

fn lanes4_sitofp_i32_to_f64(a: &[i32], out: &mut [f64]) {
    for block in 0..out.len() / 4 {
        lanes4_sitofp_i32_to_f64_at(a, out, block * 4);
    }
}

fn lanes8_sitofp_i32_to_f64_at(a: &[i32], out: &mut [f64], i: usize) {
    out[i] = a[i] as f64;
    out[i + 1] = a[i + 1] as f64;
    out[i + 2] = a[i + 2] as f64;
    out[i + 3] = a[i + 3] as f64;
    out[i + 4] = a[i + 4] as f64;
    out[i + 5] = a[i + 5] as f64;
    out[i + 6] = a[i + 6] as f64;
    out[i + 7] = a[i + 7] as f64;
}

fn lanes8_sitofp_i32_to_f64(a: &[i32], out: &mut [f64]) {
    for block in 0..out.len() / 8 {
        lanes8_sitofp_i32_to_f64_at(a, out, block * 8);
    }
}

fn lanes2_sitofp_i16_to_f64_at(a: &[i16], out: &mut [f64], i: usize) {
    out[i] = a[i] as f64;
    out[i + 1] = a[i + 1] as f64;
}

fn lanes2_sitofp_i16_to_f64(a: &[i16], out: &mut [f64]) {
    for block in 0..out.len() / 2 {
        lanes2_sitofp_i16_to_f64_at(a, out, block * 2);
    }
}

fn lanes_i16_to_f64(rounds: usize, n: usize, apply: fn(&[i16], &mut [f64])) -> (u128, u64) {
    let mut state = 37u64;
    let a: Vec<i16> = (0..n)
        .map(|_| {
            state = next(state);
            (state) as i16
        })
        .collect();
    let mut out = vec![0.0f64; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_f64(&out, 14695981039346656037),
    )
}

fn lanes4_sitofp_i16_to_f64_at(a: &[i16], out: &mut [f64], i: usize) {
    out[i] = a[i] as f64;
    out[i + 1] = a[i + 1] as f64;
    out[i + 2] = a[i + 2] as f64;
    out[i + 3] = a[i + 3] as f64;
}

fn lanes4_sitofp_i16_to_f64(a: &[i16], out: &mut [f64]) {
    for block in 0..out.len() / 4 {
        lanes4_sitofp_i16_to_f64_at(a, out, block * 4);
    }
}

fn lanes8_sitofp_i16_to_f64_at(a: &[i16], out: &mut [f64], i: usize) {
    out[i] = a[i] as f64;
    out[i + 1] = a[i + 1] as f64;
    out[i + 2] = a[i + 2] as f64;
    out[i + 3] = a[i + 3] as f64;
    out[i + 4] = a[i + 4] as f64;
    out[i + 5] = a[i + 5] as f64;
    out[i + 6] = a[i + 6] as f64;
    out[i + 7] = a[i + 7] as f64;
}

fn lanes8_sitofp_i16_to_f64(a: &[i16], out: &mut [f64]) {
    for block in 0..out.len() / 8 {
        lanes8_sitofp_i16_to_f64_at(a, out, block * 8);
    }
}

fn lanes2_sitofp_i8_to_f64_at(a: &[i8], out: &mut [f64], i: usize) {
    out[i] = a[i] as f64;
    out[i + 1] = a[i + 1] as f64;
}

fn lanes2_sitofp_i8_to_f64(a: &[i8], out: &mut [f64]) {
    for block in 0..out.len() / 2 {
        lanes2_sitofp_i8_to_f64_at(a, out, block * 2);
    }
}

fn lanes_i8_to_f64(rounds: usize, n: usize, apply: fn(&[i8], &mut [f64])) -> (u128, u64) {
    let mut state = 37u64;
    let a: Vec<i8> = (0..n)
        .map(|_| {
            state = next(state);
            (state) as i8
        })
        .collect();
    let mut out = vec![0.0f64; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_f64(&out, 14695981039346656037),
    )
}

fn lanes4_sitofp_i8_to_f64_at(a: &[i8], out: &mut [f64], i: usize) {
    out[i] = a[i] as f64;
    out[i + 1] = a[i + 1] as f64;
    out[i + 2] = a[i + 2] as f64;
    out[i + 3] = a[i + 3] as f64;
}

fn lanes4_sitofp_i8_to_f64(a: &[i8], out: &mut [f64]) {
    for block in 0..out.len() / 4 {
        lanes4_sitofp_i8_to_f64_at(a, out, block * 4);
    }
}

fn lanes8_sitofp_i8_to_f64_at(a: &[i8], out: &mut [f64], i: usize) {
    out[i] = a[i] as f64;
    out[i + 1] = a[i + 1] as f64;
    out[i + 2] = a[i + 2] as f64;
    out[i + 3] = a[i + 3] as f64;
    out[i + 4] = a[i + 4] as f64;
    out[i + 5] = a[i + 5] as f64;
    out[i + 6] = a[i + 6] as f64;
    out[i + 7] = a[i + 7] as f64;
}

fn lanes8_sitofp_i8_to_f64(a: &[i8], out: &mut [f64]) {
    for block in 0..out.len() / 8 {
        lanes8_sitofp_i8_to_f64_at(a, out, block * 8);
    }
}

fn lanes2_sitofp_i64_to_f32_at(a: &[i64], out: &mut [f32], i: usize) {
    out[i] = a[i] as f32;
    out[i + 1] = a[i + 1] as f32;
}

fn lanes2_sitofp_i64_to_f32(a: &[i64], out: &mut [f32]) {
    for block in 0..out.len() / 2 {
        lanes2_sitofp_i64_to_f32_at(a, out, block * 2);
    }
}

fn lanes_i64_to_f32(rounds: usize, n: usize, apply: fn(&[i64], &mut [f32])) -> (u128, u64) {
    let mut state = 37u64;
    let a: Vec<i64> = (0..n)
        .map(|_| {
            state = next(state);
            (state) as i64
        })
        .collect();
    let mut out = vec![0.0f32; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_f32(&out, 14695981039346656037),
    )
}

fn lanes4_sitofp_i64_to_f32_at(a: &[i64], out: &mut [f32], i: usize) {
    out[i] = a[i] as f32;
    out[i + 1] = a[i + 1] as f32;
    out[i + 2] = a[i + 2] as f32;
    out[i + 3] = a[i + 3] as f32;
}

fn lanes4_sitofp_i64_to_f32(a: &[i64], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        lanes4_sitofp_i64_to_f32_at(a, out, block * 4);
    }
}

fn lanes8_sitofp_i64_to_f32_at(a: &[i64], out: &mut [f32], i: usize) {
    out[i] = a[i] as f32;
    out[i + 1] = a[i + 1] as f32;
    out[i + 2] = a[i + 2] as f32;
    out[i + 3] = a[i + 3] as f32;
    out[i + 4] = a[i + 4] as f32;
    out[i + 5] = a[i + 5] as f32;
    out[i + 6] = a[i + 6] as f32;
    out[i + 7] = a[i + 7] as f32;
}

fn lanes8_sitofp_i64_to_f32(a: &[i64], out: &mut [f32]) {
    for block in 0..out.len() / 8 {
        lanes8_sitofp_i64_to_f32_at(a, out, block * 8);
    }
}

fn lanes4_sitofp_i32_to_f32_at(a: &[i32], out: &mut [f32], i: usize) {
    out[i] = a[i] as f32;
    out[i + 1] = a[i + 1] as f32;
    out[i + 2] = a[i + 2] as f32;
    out[i + 3] = a[i + 3] as f32;
}

fn lanes4_sitofp_i32_to_f32(a: &[i32], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        lanes4_sitofp_i32_to_f32_at(a, out, block * 4);
    }
}

fn lanes_i32_to_f32(rounds: usize, n: usize, apply: fn(&[i32], &mut [f32])) -> (u128, u64) {
    let mut state = 37u64;
    let a: Vec<i32> = (0..n)
        .map(|_| {
            state = next(state);
            (state) as i32
        })
        .collect();
    let mut out = vec![0.0f32; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_f32(&out, 14695981039346656037),
    )
}

fn lanes8_sitofp_i32_to_f32_at(a: &[i32], out: &mut [f32], i: usize) {
    out[i] = a[i] as f32;
    out[i + 1] = a[i + 1] as f32;
    out[i + 2] = a[i + 2] as f32;
    out[i + 3] = a[i + 3] as f32;
    out[i + 4] = a[i + 4] as f32;
    out[i + 5] = a[i + 5] as f32;
    out[i + 6] = a[i + 6] as f32;
    out[i + 7] = a[i + 7] as f32;
}

fn lanes8_sitofp_i32_to_f32(a: &[i32], out: &mut [f32]) {
    for block in 0..out.len() / 8 {
        lanes8_sitofp_i32_to_f32_at(a, out, block * 8);
    }
}

fn lanes16_sitofp_i32_to_f32_at(a: &[i32], out: &mut [f32], i: usize) {
    out[i] = a[i] as f32;
    out[i + 1] = a[i + 1] as f32;
    out[i + 2] = a[i + 2] as f32;
    out[i + 3] = a[i + 3] as f32;
    out[i + 4] = a[i + 4] as f32;
    out[i + 5] = a[i + 5] as f32;
    out[i + 6] = a[i + 6] as f32;
    out[i + 7] = a[i + 7] as f32;
    out[i + 8] = a[i + 8] as f32;
    out[i + 9] = a[i + 9] as f32;
    out[i + 10] = a[i + 10] as f32;
    out[i + 11] = a[i + 11] as f32;
    out[i + 12] = a[i + 12] as f32;
    out[i + 13] = a[i + 13] as f32;
    out[i + 14] = a[i + 14] as f32;
    out[i + 15] = a[i + 15] as f32;
}

fn lanes16_sitofp_i32_to_f32(a: &[i32], out: &mut [f32]) {
    for block in 0..out.len() / 16 {
        lanes16_sitofp_i32_to_f32_at(a, out, block * 16);
    }
}

fn lanes4_sitofp_i16_to_f32_at(a: &[i16], out: &mut [f32], i: usize) {
    out[i] = a[i] as f32;
    out[i + 1] = a[i + 1] as f32;
    out[i + 2] = a[i + 2] as f32;
    out[i + 3] = a[i + 3] as f32;
}

fn lanes4_sitofp_i16_to_f32(a: &[i16], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        lanes4_sitofp_i16_to_f32_at(a, out, block * 4);
    }
}

fn lanes_i16_to_f32(rounds: usize, n: usize, apply: fn(&[i16], &mut [f32])) -> (u128, u64) {
    let mut state = 37u64;
    let a: Vec<i16> = (0..n)
        .map(|_| {
            state = next(state);
            (state) as i16
        })
        .collect();
    let mut out = vec![0.0f32; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_f32(&out, 14695981039346656037),
    )
}

fn lanes8_sitofp_i16_to_f32_at(a: &[i16], out: &mut [f32], i: usize) {
    out[i] = a[i] as f32;
    out[i + 1] = a[i + 1] as f32;
    out[i + 2] = a[i + 2] as f32;
    out[i + 3] = a[i + 3] as f32;
    out[i + 4] = a[i + 4] as f32;
    out[i + 5] = a[i + 5] as f32;
    out[i + 6] = a[i + 6] as f32;
    out[i + 7] = a[i + 7] as f32;
}

fn lanes8_sitofp_i16_to_f32(a: &[i16], out: &mut [f32]) {
    for block in 0..out.len() / 8 {
        lanes8_sitofp_i16_to_f32_at(a, out, block * 8);
    }
}

fn lanes16_sitofp_i16_to_f32_at(a: &[i16], out: &mut [f32], i: usize) {
    out[i] = a[i] as f32;
    out[i + 1] = a[i + 1] as f32;
    out[i + 2] = a[i + 2] as f32;
    out[i + 3] = a[i + 3] as f32;
    out[i + 4] = a[i + 4] as f32;
    out[i + 5] = a[i + 5] as f32;
    out[i + 6] = a[i + 6] as f32;
    out[i + 7] = a[i + 7] as f32;
    out[i + 8] = a[i + 8] as f32;
    out[i + 9] = a[i + 9] as f32;
    out[i + 10] = a[i + 10] as f32;
    out[i + 11] = a[i + 11] as f32;
    out[i + 12] = a[i + 12] as f32;
    out[i + 13] = a[i + 13] as f32;
    out[i + 14] = a[i + 14] as f32;
    out[i + 15] = a[i + 15] as f32;
}

fn lanes16_sitofp_i16_to_f32(a: &[i16], out: &mut [f32]) {
    for block in 0..out.len() / 16 {
        lanes16_sitofp_i16_to_f32_at(a, out, block * 16);
    }
}

fn lanes4_sitofp_i8_to_f32_at(a: &[i8], out: &mut [f32], i: usize) {
    out[i] = a[i] as f32;
    out[i + 1] = a[i + 1] as f32;
    out[i + 2] = a[i + 2] as f32;
    out[i + 3] = a[i + 3] as f32;
}

fn lanes4_sitofp_i8_to_f32(a: &[i8], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        lanes4_sitofp_i8_to_f32_at(a, out, block * 4);
    }
}

fn lanes_i8_to_f32(rounds: usize, n: usize, apply: fn(&[i8], &mut [f32])) -> (u128, u64) {
    let mut state = 37u64;
    let a: Vec<i8> = (0..n)
        .map(|_| {
            state = next(state);
            (state) as i8
        })
        .collect();
    let mut out = vec![0.0f32; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_f32(&out, 14695981039346656037),
    )
}

fn lanes8_sitofp_i8_to_f32_at(a: &[i8], out: &mut [f32], i: usize) {
    out[i] = a[i] as f32;
    out[i + 1] = a[i + 1] as f32;
    out[i + 2] = a[i + 2] as f32;
    out[i + 3] = a[i + 3] as f32;
    out[i + 4] = a[i + 4] as f32;
    out[i + 5] = a[i + 5] as f32;
    out[i + 6] = a[i + 6] as f32;
    out[i + 7] = a[i + 7] as f32;
}

fn lanes8_sitofp_i8_to_f32(a: &[i8], out: &mut [f32]) {
    for block in 0..out.len() / 8 {
        lanes8_sitofp_i8_to_f32_at(a, out, block * 8);
    }
}

fn lanes16_sitofp_i8_to_f32_at(a: &[i8], out: &mut [f32], i: usize) {
    out[i] = a[i] as f32;
    out[i + 1] = a[i + 1] as f32;
    out[i + 2] = a[i + 2] as f32;
    out[i + 3] = a[i + 3] as f32;
    out[i + 4] = a[i + 4] as f32;
    out[i + 5] = a[i + 5] as f32;
    out[i + 6] = a[i + 6] as f32;
    out[i + 7] = a[i + 7] as f32;
    out[i + 8] = a[i + 8] as f32;
    out[i + 9] = a[i + 9] as f32;
    out[i + 10] = a[i + 10] as f32;
    out[i + 11] = a[i + 11] as f32;
    out[i + 12] = a[i + 12] as f32;
    out[i + 13] = a[i + 13] as f32;
    out[i + 14] = a[i + 14] as f32;
    out[i + 15] = a[i + 15] as f32;
}

fn lanes16_sitofp_i8_to_f32(a: &[i8], out: &mut [f32]) {
    for block in 0..out.len() / 16 {
        lanes16_sitofp_i8_to_f32_at(a, out, block * 16);
    }
}

fn lanes4_sitofp_with_const_i32_to_f64_at(a: &[i32], out: &mut [f64], i: usize) {
    out[i] = a[i] as f64;
    out[i + 1] = a[i + 1] as f64;
    out[i + 2] = 0.0;
    out[i + 3] = 1.0;
}

fn lanes4_sitofp_with_const_i32_to_f64(a: &[i32], out: &mut [f64]) {
    for block in 0..out.len() / 4 {
        lanes4_sitofp_with_const_i32_to_f64_at(a, out, block * 4);
    }
}

fn lanes4_sitofp_with_zeroinitializer_i32_to_f64_at(a: &[i32], out: &mut [f64], i: usize) {
    out[i] = a[i] as f64;
    out[i + 1] = a[i + 1] as f64;
    out[i + 2] = 0.0;
    out[i + 3] = 0.0;
}

fn lanes4_sitofp_with_zeroinitializer_i32_to_f64(a: &[i32], out: &mut [f64]) {
    for block in 0..out.len() / 4 {
        lanes4_sitofp_with_zeroinitializer_i32_to_f64_at(a, out, block * 4);
    }
}

fn lanes2_sqrt_f64_at(a: &[f64], out: &mut [f64], i: usize) {
    out[i] = a[i].sqrt();
    out[i + 1] = a[i + 1].sqrt();
}

fn lanes2_sqrt_f64(a: &[f64], out: &mut [f64]) {
    for block in 0..out.len() / 2 {
        lanes2_sqrt_f64_at(a, out, block * 2);
    }
}

fn lanes4_sqrt_f64_at(a: &[f64], out: &mut [f64], i: usize) {
    out[i] = a[i].sqrt();
    out[i + 1] = a[i + 1].sqrt();
    out[i + 2] = a[i + 2].sqrt();
    out[i + 3] = a[i + 3].sqrt();
}

fn lanes4_sqrt_f64(a: &[f64], out: &mut [f64]) {
    for block in 0..out.len() / 4 {
        lanes4_sqrt_f64_at(a, out, block * 4);
    }
}

fn lanes8_sqrt_f64_at(a: &[f64], out: &mut [f64], i: usize) {
    out[i] = a[i].sqrt();
    out[i + 1] = a[i + 1].sqrt();
    out[i + 2] = a[i + 2].sqrt();
    out[i + 3] = a[i + 3].sqrt();
    out[i + 4] = a[i + 4].sqrt();
    out[i + 5] = a[i + 5].sqrt();
    out[i + 6] = a[i + 6].sqrt();
    out[i + 7] = a[i + 7].sqrt();
}

fn lanes8_sqrt_f64(a: &[f64], out: &mut [f64]) {
    for block in 0..out.len() / 8 {
        lanes8_sqrt_f64_at(a, out, block * 8);
    }
}

fn lanes8_sqrt_f32_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i].sqrt();
    out[i + 1] = a[i + 1].sqrt();
    out[i + 2] = a[i + 2].sqrt();
    out[i + 3] = a[i + 3].sqrt();
    out[i + 4] = a[i + 4].sqrt();
    out[i + 5] = a[i + 5].sqrt();
    out[i + 6] = a[i + 6].sqrt();
    out[i + 7] = a[i + 7].sqrt();
}

fn lanes8_sqrt_f32(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 8 {
        lanes8_sqrt_f32_at(a, out, block * 8);
    }
}

fn lanes16_sqrt_f32_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i] = a[i].sqrt();
    out[i + 1] = a[i + 1].sqrt();
    out[i + 2] = a[i + 2].sqrt();
    out[i + 3] = a[i + 3].sqrt();
    out[i + 4] = a[i + 4].sqrt();
    out[i + 5] = a[i + 5].sqrt();
    out[i + 6] = a[i + 6].sqrt();
    out[i + 7] = a[i + 7].sqrt();
    out[i + 8] = a[i + 8].sqrt();
    out[i + 9] = a[i + 9].sqrt();
    out[i + 10] = a[i + 10].sqrt();
    out[i + 11] = a[i + 11].sqrt();
    out[i + 12] = a[i + 12].sqrt();
    out[i + 13] = a[i + 13].sqrt();
    out[i + 14] = a[i + 14].sqrt();
    out[i + 15] = a[i + 15].sqrt();
}

fn lanes16_sqrt_f32(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 16 {
        lanes16_sqrt_f32_at(a, out, block * 16);
    }
}

fn lanes2_uitofp_u64_to_f64_at(a: &[u64], out: &mut [f64], i: usize) {
    out[i] = a[i] as f64;
    out[i + 1] = a[i + 1] as f64;
}

fn lanes2_uitofp_u64_to_f64(a: &[u64], out: &mut [f64]) {
    for block in 0..out.len() / 2 {
        lanes2_uitofp_u64_to_f64_at(a, out, block * 2);
    }
}

fn lanes_u64_to_f64(rounds: usize, n: usize, apply: fn(&[u64], &mut [f64])) -> (u128, u64) {
    let mut state = 37u64;
    let a: Vec<u64> = (0..n)
        .map(|_| {
            state = next(state);
            (state) as u64
        })
        .collect();
    let mut out = vec![0.0f64; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_f64(&out, 14695981039346656037),
    )
}

fn lanes4_uitofp_u64_to_f64_at(a: &[u64], out: &mut [f64], i: usize) {
    out[i] = a[i] as f64;
    out[i + 1] = a[i + 1] as f64;
    out[i + 2] = a[i + 2] as f64;
    out[i + 3] = a[i + 3] as f64;
}

fn lanes4_uitofp_u64_to_f64(a: &[u64], out: &mut [f64]) {
    for block in 0..out.len() / 4 {
        lanes4_uitofp_u64_to_f64_at(a, out, block * 4);
    }
}

fn lanes8_uitofp_u64_to_f64_at(a: &[u64], out: &mut [f64], i: usize) {
    out[i] = a[i] as f64;
    out[i + 1] = a[i + 1] as f64;
    out[i + 2] = a[i + 2] as f64;
    out[i + 3] = a[i + 3] as f64;
    out[i + 4] = a[i + 4] as f64;
    out[i + 5] = a[i + 5] as f64;
    out[i + 6] = a[i + 6] as f64;
    out[i + 7] = a[i + 7] as f64;
}

fn lanes8_uitofp_u64_to_f64(a: &[u64], out: &mut [f64]) {
    for block in 0..out.len() / 8 {
        lanes8_uitofp_u64_to_f64_at(a, out, block * 8);
    }
}

fn lanes2_uitofp_u32_to_f64_at(a: &[u32], out: &mut [f64], i: usize) {
    out[i] = a[i] as f64;
    out[i + 1] = a[i + 1] as f64;
}

fn lanes2_uitofp_u32_to_f64(a: &[u32], out: &mut [f64]) {
    for block in 0..out.len() / 2 {
        lanes2_uitofp_u32_to_f64_at(a, out, block * 2);
    }
}

fn lanes_u32_to_f64(rounds: usize, n: usize, apply: fn(&[u32], &mut [f64])) -> (u128, u64) {
    let mut state = 37u64;
    let a: Vec<u32> = (0..n)
        .map(|_| {
            state = next(state);
            (state) as u32
        })
        .collect();
    let mut out = vec![0.0f64; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_f64(&out, 14695981039346656037),
    )
}

fn lanes4_uitofp_u32_to_f64_at(a: &[u32], out: &mut [f64], i: usize) {
    out[i] = a[i] as f64;
    out[i + 1] = a[i + 1] as f64;
    out[i + 2] = a[i + 2] as f64;
    out[i + 3] = a[i + 3] as f64;
}

fn lanes4_uitofp_u32_to_f64(a: &[u32], out: &mut [f64]) {
    for block in 0..out.len() / 4 {
        lanes4_uitofp_u32_to_f64_at(a, out, block * 4);
    }
}

fn lanes8_uitofp_u32_to_f64_at(a: &[u32], out: &mut [f64], i: usize) {
    out[i] = a[i] as f64;
    out[i + 1] = a[i + 1] as f64;
    out[i + 2] = a[i + 2] as f64;
    out[i + 3] = a[i + 3] as f64;
    out[i + 4] = a[i + 4] as f64;
    out[i + 5] = a[i + 5] as f64;
    out[i + 6] = a[i + 6] as f64;
    out[i + 7] = a[i + 7] as f64;
}

fn lanes8_uitofp_u32_to_f64(a: &[u32], out: &mut [f64]) {
    for block in 0..out.len() / 8 {
        lanes8_uitofp_u32_to_f64_at(a, out, block * 8);
    }
}

fn lanes2_uitofp_u16_to_f64_at(a: &[u16], out: &mut [f64], i: usize) {
    out[i] = a[i] as f64;
    out[i + 1] = a[i + 1] as f64;
}

fn lanes2_uitofp_u16_to_f64(a: &[u16], out: &mut [f64]) {
    for block in 0..out.len() / 2 {
        lanes2_uitofp_u16_to_f64_at(a, out, block * 2);
    }
}

fn lanes_u16_to_f64(rounds: usize, n: usize, apply: fn(&[u16], &mut [f64])) -> (u128, u64) {
    let mut state = 37u64;
    let a: Vec<u16> = (0..n)
        .map(|_| {
            state = next(state);
            (state) as u16
        })
        .collect();
    let mut out = vec![0.0f64; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_f64(&out, 14695981039346656037),
    )
}

fn lanes4_uitofp_u16_to_f64_at(a: &[u16], out: &mut [f64], i: usize) {
    out[i] = a[i] as f64;
    out[i + 1] = a[i + 1] as f64;
    out[i + 2] = a[i + 2] as f64;
    out[i + 3] = a[i + 3] as f64;
}

fn lanes4_uitofp_u16_to_f64(a: &[u16], out: &mut [f64]) {
    for block in 0..out.len() / 4 {
        lanes4_uitofp_u16_to_f64_at(a, out, block * 4);
    }
}

fn lanes8_uitofp_u16_to_f64_at(a: &[u16], out: &mut [f64], i: usize) {
    out[i] = a[i] as f64;
    out[i + 1] = a[i + 1] as f64;
    out[i + 2] = a[i + 2] as f64;
    out[i + 3] = a[i + 3] as f64;
    out[i + 4] = a[i + 4] as f64;
    out[i + 5] = a[i + 5] as f64;
    out[i + 6] = a[i + 6] as f64;
    out[i + 7] = a[i + 7] as f64;
}

fn lanes8_uitofp_u16_to_f64(a: &[u16], out: &mut [f64]) {
    for block in 0..out.len() / 8 {
        lanes8_uitofp_u16_to_f64_at(a, out, block * 8);
    }
}

fn lanes2_uitofp_u8_to_f64_at(a: &[u8], out: &mut [f64], i: usize) {
    out[i] = a[i] as f64;
    out[i + 1] = a[i + 1] as f64;
}

fn lanes2_uitofp_u8_to_f64(a: &[u8], out: &mut [f64]) {
    for block in 0..out.len() / 2 {
        lanes2_uitofp_u8_to_f64_at(a, out, block * 2);
    }
}

fn lanes_u8_to_f64(rounds: usize, n: usize, apply: fn(&[u8], &mut [f64])) -> (u128, u64) {
    let mut state = 37u64;
    let a: Vec<u8> = (0..n)
        .map(|_| {
            state = next(state);
            (state) as u8
        })
        .collect();
    let mut out = vec![0.0f64; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_f64(&out, 14695981039346656037),
    )
}

fn lanes4_uitofp_u8_to_f64_at(a: &[u8], out: &mut [f64], i: usize) {
    out[i] = a[i] as f64;
    out[i + 1] = a[i + 1] as f64;
    out[i + 2] = a[i + 2] as f64;
    out[i + 3] = a[i + 3] as f64;
}

fn lanes4_uitofp_u8_to_f64(a: &[u8], out: &mut [f64]) {
    for block in 0..out.len() / 4 {
        lanes4_uitofp_u8_to_f64_at(a, out, block * 4);
    }
}

fn lanes8_uitofp_u8_to_f64_at(a: &[u8], out: &mut [f64], i: usize) {
    out[i] = a[i] as f64;
    out[i + 1] = a[i + 1] as f64;
    out[i + 2] = a[i + 2] as f64;
    out[i + 3] = a[i + 3] as f64;
    out[i + 4] = a[i + 4] as f64;
    out[i + 5] = a[i + 5] as f64;
    out[i + 6] = a[i + 6] as f64;
    out[i + 7] = a[i + 7] as f64;
}

fn lanes8_uitofp_u8_to_f64(a: &[u8], out: &mut [f64]) {
    for block in 0..out.len() / 8 {
        lanes8_uitofp_u8_to_f64_at(a, out, block * 8);
    }
}

fn lanes2_uitofp_u64_to_f32_at(a: &[u64], out: &mut [f32], i: usize) {
    out[i] = a[i] as f32;
    out[i + 1] = a[i + 1] as f32;
}

fn lanes2_uitofp_u64_to_f32(a: &[u64], out: &mut [f32]) {
    for block in 0..out.len() / 2 {
        lanes2_uitofp_u64_to_f32_at(a, out, block * 2);
    }
}

fn lanes_u64_to_f32(rounds: usize, n: usize, apply: fn(&[u64], &mut [f32])) -> (u128, u64) {
    let mut state = 37u64;
    let a: Vec<u64> = (0..n)
        .map(|_| {
            state = next(state);
            (state) as u64
        })
        .collect();
    let mut out = vec![0.0f32; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_f32(&out, 14695981039346656037),
    )
}

fn lanes2_uitofp_divide_u64_to_f32_at(a: &[u64], out: &mut [f32], i: usize) {
    out[i] = a[i] as f32 / 3.0;
    out[i + 1] = a[i + 1] as f32 / 3.0;
}

fn lanes2_uitofp_divide_u64_to_f32(a: &[u64], out: &mut [f32]) {
    for block in 0..out.len() / 2 {
        lanes2_uitofp_divide_u64_to_f32_at(a, out, block * 2);
    }
}

fn lanes4_uitofp_u64_to_f32_at(a: &[u64], out: &mut [f32], i: usize) {
    out[i] = a[i] as f32;
    out[i + 1] = a[i + 1] as f32;
    out[i + 2] = a[i + 2] as f32;
    out[i + 3] = a[i + 3] as f32;
}

fn lanes4_uitofp_u64_to_f32(a: &[u64], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        lanes4_uitofp_u64_to_f32_at(a, out, block * 4);
    }
}

fn lanes8_uitofp_u64_to_f32_at(a: &[u64], out: &mut [f32], i: usize) {
    out[i] = a[i] as f32;
    out[i + 1] = a[i + 1] as f32;
    out[i + 2] = a[i + 2] as f32;
    out[i + 3] = a[i + 3] as f32;
    out[i + 4] = a[i + 4] as f32;
    out[i + 5] = a[i + 5] as f32;
    out[i + 6] = a[i + 6] as f32;
    out[i + 7] = a[i + 7] as f32;
}

fn lanes8_uitofp_u64_to_f32(a: &[u64], out: &mut [f32]) {
    for block in 0..out.len() / 8 {
        lanes8_uitofp_u64_to_f32_at(a, out, block * 8);
    }
}

fn lanes4_uitofp_u32_to_f32_at(a: &[u32], out: &mut [f32], i: usize) {
    out[i] = a[i] as f32;
    out[i + 1] = a[i + 1] as f32;
    out[i + 2] = a[i + 2] as f32;
    out[i + 3] = a[i + 3] as f32;
}

fn lanes4_uitofp_u32_to_f32(a: &[u32], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        lanes4_uitofp_u32_to_f32_at(a, out, block * 4);
    }
}

fn lanes_u32_to_f32(rounds: usize, n: usize, apply: fn(&[u32], &mut [f32])) -> (u128, u64) {
    let mut state = 37u64;
    let a: Vec<u32> = (0..n)
        .map(|_| {
            state = next(state);
            (state) as u32
        })
        .collect();
    let mut out = vec![0.0f32; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_f32(&out, 14695981039346656037),
    )
}

fn lanes8_uitofp_u32_to_f32_at(a: &[u32], out: &mut [f32], i: usize) {
    out[i] = a[i] as f32;
    out[i + 1] = a[i + 1] as f32;
    out[i + 2] = a[i + 2] as f32;
    out[i + 3] = a[i + 3] as f32;
    out[i + 4] = a[i + 4] as f32;
    out[i + 5] = a[i + 5] as f32;
    out[i + 6] = a[i + 6] as f32;
    out[i + 7] = a[i + 7] as f32;
}

fn lanes8_uitofp_u32_to_f32(a: &[u32], out: &mut [f32]) {
    for block in 0..out.len() / 8 {
        lanes8_uitofp_u32_to_f32_at(a, out, block * 8);
    }
}

fn lanes16_uitofp_u32_to_f32_at(a: &[u32], out: &mut [f32], i: usize) {
    out[i] = a[i] as f32;
    out[i + 1] = a[i + 1] as f32;
    out[i + 2] = a[i + 2] as f32;
    out[i + 3] = a[i + 3] as f32;
    out[i + 4] = a[i + 4] as f32;
    out[i + 5] = a[i + 5] as f32;
    out[i + 6] = a[i + 6] as f32;
    out[i + 7] = a[i + 7] as f32;
    out[i + 8] = a[i + 8] as f32;
    out[i + 9] = a[i + 9] as f32;
    out[i + 10] = a[i + 10] as f32;
    out[i + 11] = a[i + 11] as f32;
    out[i + 12] = a[i + 12] as f32;
    out[i + 13] = a[i + 13] as f32;
    out[i + 14] = a[i + 14] as f32;
    out[i + 15] = a[i + 15] as f32;
}

fn lanes16_uitofp_u32_to_f32(a: &[u32], out: &mut [f32]) {
    for block in 0..out.len() / 16 {
        lanes16_uitofp_u32_to_f32_at(a, out, block * 16);
    }
}

fn lanes4_uitofp_u16_to_f32_at(a: &[u16], out: &mut [f32], i: usize) {
    out[i] = a[i] as f32;
    out[i + 1] = a[i + 1] as f32;
    out[i + 2] = a[i + 2] as f32;
    out[i + 3] = a[i + 3] as f32;
}

fn lanes4_uitofp_u16_to_f32(a: &[u16], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        lanes4_uitofp_u16_to_f32_at(a, out, block * 4);
    }
}

fn lanes_u16_to_f32(rounds: usize, n: usize, apply: fn(&[u16], &mut [f32])) -> (u128, u64) {
    let mut state = 37u64;
    let a: Vec<u16> = (0..n)
        .map(|_| {
            state = next(state);
            (state) as u16
        })
        .collect();
    let mut out = vec![0.0f32; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_f32(&out, 14695981039346656037),
    )
}

fn lanes8_uitofp_u16_to_f32_at(a: &[u16], out: &mut [f32], i: usize) {
    out[i] = a[i] as f32;
    out[i + 1] = a[i + 1] as f32;
    out[i + 2] = a[i + 2] as f32;
    out[i + 3] = a[i + 3] as f32;
    out[i + 4] = a[i + 4] as f32;
    out[i + 5] = a[i + 5] as f32;
    out[i + 6] = a[i + 6] as f32;
    out[i + 7] = a[i + 7] as f32;
}

fn lanes8_uitofp_u16_to_f32(a: &[u16], out: &mut [f32]) {
    for block in 0..out.len() / 8 {
        lanes8_uitofp_u16_to_f32_at(a, out, block * 8);
    }
}

fn lanes16_uitofp_u16_to_f32_at(a: &[u16], out: &mut [f32], i: usize) {
    out[i] = a[i] as f32;
    out[i + 1] = a[i + 1] as f32;
    out[i + 2] = a[i + 2] as f32;
    out[i + 3] = a[i + 3] as f32;
    out[i + 4] = a[i + 4] as f32;
    out[i + 5] = a[i + 5] as f32;
    out[i + 6] = a[i + 6] as f32;
    out[i + 7] = a[i + 7] as f32;
    out[i + 8] = a[i + 8] as f32;
    out[i + 9] = a[i + 9] as f32;
    out[i + 10] = a[i + 10] as f32;
    out[i + 11] = a[i + 11] as f32;
    out[i + 12] = a[i + 12] as f32;
    out[i + 13] = a[i + 13] as f32;
    out[i + 14] = a[i + 14] as f32;
    out[i + 15] = a[i + 15] as f32;
}

fn lanes16_uitofp_u16_to_f32(a: &[u16], out: &mut [f32]) {
    for block in 0..out.len() / 16 {
        lanes16_uitofp_u16_to_f32_at(a, out, block * 16);
    }
}

fn lanes4_uitofp_u8_to_f32_at(a: &[u8], out: &mut [f32], i: usize) {
    out[i] = a[i] as f32;
    out[i + 1] = a[i + 1] as f32;
    out[i + 2] = a[i + 2] as f32;
    out[i + 3] = a[i + 3] as f32;
}

fn lanes4_uitofp_u8_to_f32(a: &[u8], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        lanes4_uitofp_u8_to_f32_at(a, out, block * 4);
    }
}

fn lanes_u8_to_f32(rounds: usize, n: usize, apply: fn(&[u8], &mut [f32])) -> (u128, u64) {
    let mut state = 37u64;
    let a: Vec<u8> = (0..n)
        .map(|_| {
            state = next(state);
            (state) as u8
        })
        .collect();
    let mut out = vec![0.0f32; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_f32(&out, 14695981039346656037),
    )
}

fn lanes8_uitofp_u8_to_f32_at(a: &[u8], out: &mut [f32], i: usize) {
    out[i] = a[i] as f32;
    out[i + 1] = a[i + 1] as f32;
    out[i + 2] = a[i + 2] as f32;
    out[i + 3] = a[i + 3] as f32;
    out[i + 4] = a[i + 4] as f32;
    out[i + 5] = a[i + 5] as f32;
    out[i + 6] = a[i + 6] as f32;
    out[i + 7] = a[i + 7] as f32;
}

fn lanes8_uitofp_u8_to_f32(a: &[u8], out: &mut [f32]) {
    for block in 0..out.len() / 8 {
        lanes8_uitofp_u8_to_f32_at(a, out, block * 8);
    }
}

fn lanes16_uitofp_u8_to_f32_at(a: &[u8], out: &mut [f32], i: usize) {
    out[i] = a[i] as f32;
    out[i + 1] = a[i + 1] as f32;
    out[i + 2] = a[i + 2] as f32;
    out[i + 3] = a[i + 3] as f32;
    out[i + 4] = a[i + 4] as f32;
    out[i + 5] = a[i + 5] as f32;
    out[i + 6] = a[i + 6] as f32;
    out[i + 7] = a[i + 7] as f32;
    out[i + 8] = a[i + 8] as f32;
    out[i + 9] = a[i + 9] as f32;
    out[i + 10] = a[i + 10] as f32;
    out[i + 11] = a[i + 11] as f32;
    out[i + 12] = a[i + 12] as f32;
    out[i + 13] = a[i + 13] as f32;
    out[i + 14] = a[i + 14] as f32;
    out[i + 15] = a[i + 15] as f32;
}

fn lanes16_uitofp_u8_to_f32(a: &[u8], out: &mut [f32]) {
    for block in 0..out.len() / 16 {
        lanes16_uitofp_u8_to_f32_at(a, out, block * 16);
    }
}

fn increment_5_u8(a: &[u8], b: &mut [u8]) {
    for i in 0..5 {
        b[i] = a[i].wrapping_add(1);
    }
}
fn time_increment_5_u8(rounds: usize) -> (u128, u64) {
    let a = small_u8(5, 35);
    let mut b = small_u8(5, 65);
    let start = Instant::now();
    for _ in 0..rounds {
        increment_5_u8(black_box(&a), black_box(&mut b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 5) as u128,
        hash_u8(&b, 14695981039346656037),
    )
}

fn increment_5_u16(a: &[u16], b: &mut [u16]) {
    for i in 0..5 {
        b[i] = a[i].wrapping_add(1);
    }
}
fn time_increment_5_u16(rounds: usize) -> (u128, u64) {
    let a = small_u16(5, 35);
    let mut b = small_u16(5, 65);
    let start = Instant::now();
    for _ in 0..rounds {
        increment_5_u16(black_box(&a), black_box(&mut b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 5) as u128,
        hash_u16(&b, 14695981039346656037),
    )
}

fn increment_5_u32(a: &[u32], b: &mut [u32]) {
    for i in 0..5 {
        b[i] = a[i].wrapping_add(1);
    }
}
fn time_increment_5_u32(rounds: usize) -> (u128, u64) {
    let a = small_u32(5, 35);
    let mut b = small_u32(5, 65);
    let start = Instant::now();
    for _ in 0..rounds {
        increment_5_u32(black_box(&a), black_box(&mut b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 5) as u128,
        hash_u32(&b, 14695981039346656037),
    )
}

fn increment_5_u64(a: &[u64], b: &mut [u64]) {
    for i in 0..5 {
        b[i] = a[i].wrapping_add(1);
    }
}
fn time_increment_5_u64(rounds: usize) -> (u128, u64) {
    let a = small_u64(5, 35);
    let mut b = small_u64(5, 65);
    let start = Instant::now();
    for _ in 0..rounds {
        increment_5_u64(black_box(&a), black_box(&mut b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 5) as u128,
        hash_u64(&b, 14695981039346656037),
    )
}

fn divide_5_u64(a: &[u64], b: &mut [u64]) {
    for i in 0..5 {
        b[i] = a[i].wrapping_mul(13) / ((a[i] & 15) + 1);
    }
}
fn time_divide_5_u64(rounds: usize) -> (u128, u64) {
    let a = small_u64(5, 35);
    let mut b = small_u64(5, 65);
    let start = Instant::now();
    for _ in 0..rounds {
        divide_5_u64(black_box(&a), black_box(&mut b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 5) as u128,
        hash_u64(&b, 14695981039346656037),
    )
}

fn increment_3_u8(a: &[u8], b: &mut [u8]) {
    for i in 0..3 {
        b[i] = a[i].wrapping_add(1);
    }
}
fn time_increment_3_u8(rounds: usize) -> (u128, u64) {
    let a = small_u8(3, 35);
    let mut b = small_u8(3, 65);
    let start = Instant::now();
    for _ in 0..rounds {
        increment_3_u8(black_box(&a), black_box(&mut b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 3) as u128,
        hash_u8(&b, 14695981039346656037),
    )
}

fn increment_3_u16(a: &[u16], b: &mut [u16]) {
    for i in 0..3 {
        b[i] = a[i].wrapping_add(1);
    }
}
fn time_increment_3_u16(rounds: usize) -> (u128, u64) {
    let a = small_u16(3, 35);
    let mut b = small_u16(3, 65);
    let start = Instant::now();
    for _ in 0..rounds {
        increment_3_u16(black_box(&a), black_box(&mut b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 3) as u128,
        hash_u16(&b, 14695981039346656037),
    )
}

fn increment_3_u32(a: &[u32], b: &mut [u32]) {
    for i in 0..3 {
        b[i] = a[i].wrapping_add(1);
    }
}
fn time_increment_3_u32(rounds: usize) -> (u128, u64) {
    let a = small_u32(3, 35);
    let mut b = small_u32(3, 65);
    let start = Instant::now();
    for _ in 0..rounds {
        increment_3_u32(black_box(&a), black_box(&mut b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 3) as u128,
        hash_u32(&b, 14695981039346656037),
    )
}

fn increment_3_u64(a: &[u64], b: &mut [u64]) {
    for i in 0..3 {
        b[i] = a[i].wrapping_add(1);
    }
}
fn time_increment_3_u64(rounds: usize) -> (u128, u64) {
    let a = small_u64(3, 35);
    let mut b = small_u64(3, 65);
    let start = Instant::now();
    for _ in 0..rounds {
        increment_3_u64(black_box(&a), black_box(&mut b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 3) as u128,
        hash_u64(&b, 14695981039346656037),
    )
}

fn minimum_3_i8(a: &[i8], b: &mut [i8]) {
    for i in 0..3 {
        b[i] = b[i].min(a[i]);
    }
}
fn time_minimum_3_i8(rounds: usize) -> (u128, u64) {
    let a = small_i8(3, 35);
    let mut b = small_i8(3, 65);
    let start = Instant::now();
    for _ in 0..rounds {
        minimum_3_i8(black_box(&a), black_box(&mut b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 3) as u128,
        hash_i8(&b, 14695981039346656037),
    )
}

fn minimum_3_i16(a: &[i16], b: &mut [i16]) {
    for i in 0..3 {
        b[i] = b[i].min(a[i]);
    }
}
fn time_minimum_3_i16(rounds: usize) -> (u128, u64) {
    let a = small_i16(3, 35);
    let mut b = small_i16(3, 65);
    let start = Instant::now();
    for _ in 0..rounds {
        minimum_3_i16(black_box(&a), black_box(&mut b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 3) as u128,
        hash_i16(&b, 14695981039346656037),
    )
}

fn minimum_5_i8(a: &[i8], b: &mut [i8]) {
    for i in 0..5 {
        b[i] = b[i].min(a[i]);
    }
}
fn time_minimum_5_i8(rounds: usize) -> (u128, u64) {
    let a = small_i8(5, 35);
    let mut b = small_i8(5, 65);
    let start = Instant::now();
    for _ in 0..rounds {
        minimum_5_i8(black_box(&a), black_box(&mut b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 5) as u128,
        hash_i8(&b, 14695981039346656037),
    )
}

fn minimum_5_i16(a: &[i16], b: &mut [i16]) {
    for i in 0..5 {
        b[i] = b[i].min(a[i]);
    }
}
fn time_minimum_5_i16(rounds: usize) -> (u128, u64) {
    let a = small_i16(5, 35);
    let mut b = small_i16(5, 65);
    let start = Instant::now();
    for _ in 0..rounds {
        minimum_5_i16(black_box(&a), black_box(&mut b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 5) as u128,
        hash_i16(&b, 14695981039346656037),
    )
}

fn xor_3_i8(a: &[i8], b: &mut [i8]) {
    for i in 0..3 {
        b[i] = b[i] ^ a[i];
    }
}
fn time_xor_3_i8(rounds: usize) -> (u128, u64) {
    let a = small_i8(3, 35);
    let mut b = small_i8(3, 65);
    let start = Instant::now();
    for _ in 0..rounds {
        xor_3_i8(black_box(&a), black_box(&mut b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 3) as u128,
        hash_i8(&b, 14695981039346656037),
    )
}

fn xor_3_i16(a: &[i16], b: &mut [i16]) {
    for i in 0..3 {
        b[i] = b[i] ^ a[i];
    }
}
fn time_xor_3_i16(rounds: usize) -> (u128, u64) {
    let a = small_i16(3, 35);
    let mut b = small_i16(3, 65);
    let start = Instant::now();
    for _ in 0..rounds {
        xor_3_i16(black_box(&a), black_box(&mut b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 3) as u128,
        hash_i16(&b, 14695981039346656037),
    )
}

fn xor_5_i8(a: &[i8], b: &mut [i8]) {
    for i in 0..5 {
        b[i] = b[i] ^ a[i];
    }
}
fn time_xor_5_i8(rounds: usize) -> (u128, u64) {
    let a = small_i8(5, 35);
    let mut b = small_i8(5, 65);
    let start = Instant::now();
    for _ in 0..rounds {
        xor_5_i8(black_box(&a), black_box(&mut b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 5) as u128,
        hash_i8(&b, 14695981039346656037),
    )
}

fn xor_5_i16(a: &[i16], b: &mut [i16]) {
    for i in 0..5 {
        b[i] = b[i] ^ a[i];
    }
}
fn time_xor_5_i16(rounds: usize) -> (u128, u64) {
    let a = small_i16(5, 35);
    let mut b = small_i16(5, 65);
    let start = Instant::now();
    for _ in 0..rounds {
        xor_5_i16(black_box(&a), black_box(&mut b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 5) as u128,
        hash_i16(&b, 14695981039346656037),
    )
}

fn remainder_5_i32(a: &[i32], b: &mut [i32]) {
    for i in 0..5 {
        b[i] = b[i] % (a[i] | 1);
    }
}
fn time_remainder_5_i32(rounds: usize) -> (u128, u64) {
    let a = small_i32(5, 35);
    let mut b = small_i32(5, 65);
    let start = Instant::now();
    for _ in 0..rounds {
        remainder_5_i32(black_box(&a), black_box(&mut b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 5) as u128,
        hash_i32(&b, 14695981039346656037),
    )
}

fn convert_u16_to_u8(a: &[u16], b: &mut [u8]) {
    for i in 0..a.len() {
        b[i] = a[i] as u8;
    }
}
fn time_convert_u16_to_u8(rounds: usize) -> (u128, u64) {
    let a = full_u16(10000, 31);
    let mut b = full_u8(10000, 39);
    let start = Instant::now();
    for _ in 0..rounds {
        convert_u16_to_u8(black_box(&a), black_box(&mut b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 10000) as u128,
        hash_u8(&b, 14695981039346656037),
    )
}

fn convert_add_u16_to_u8(a: &[u16], b: &mut [u8]) {
    for i in 0..a.len() {
        b[i] = b[i].wrapping_add(a[i] as u8);
    }
}
fn time_convert_add_u16_to_u8(rounds: usize) -> (u128, u64) {
    let a = full_u16(10000, 31);
    let mut b = full_u8(10000, 39);
    let start = Instant::now();
    for _ in 0..rounds {
        convert_add_u16_to_u8(black_box(&a), black_box(&mut b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 10000) as u128,
        hash_u8(&b, 14695981039346656037),
    )
}

fn convert_u32_to_u8(a: &[u32], b: &mut [u8]) {
    for i in 0..a.len() {
        b[i] = a[i] as u8;
    }
}
fn time_convert_u32_to_u8(rounds: usize) -> (u128, u64) {
    let a = full_u32(10000, 31);
    let mut b = full_u8(10000, 39);
    let start = Instant::now();
    for _ in 0..rounds {
        convert_u32_to_u8(black_box(&a), black_box(&mut b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 10000) as u128,
        hash_u8(&b, 14695981039346656037),
    )
}

fn convert_add_u32_to_u8(a: &[u32], b: &mut [u8]) {
    for i in 0..a.len() {
        b[i] = b[i].wrapping_add(a[i] as u8);
    }
}
fn time_convert_add_u32_to_u8(rounds: usize) -> (u128, u64) {
    let a = full_u32(10000, 31);
    let mut b = full_u8(10000, 39);
    let start = Instant::now();
    for _ in 0..rounds {
        convert_add_u32_to_u8(black_box(&a), black_box(&mut b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 10000) as u128,
        hash_u8(&b, 14695981039346656037),
    )
}

fn convert_u64_to_u8(a: &[u64], b: &mut [u8]) {
    for i in 0..a.len() {
        b[i] = a[i] as u8;
    }
}
fn time_convert_u64_to_u8(rounds: usize) -> (u128, u64) {
    let a = full_u64(10000, 31);
    let mut b = full_u8(10000, 39);
    let start = Instant::now();
    for _ in 0..rounds {
        convert_u64_to_u8(black_box(&a), black_box(&mut b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 10000) as u128,
        hash_u8(&b, 14695981039346656037),
    )
}

fn convert_add_u64_to_u8(a: &[u64], b: &mut [u8]) {
    for i in 0..a.len() {
        b[i] = b[i].wrapping_add(a[i] as u8);
    }
}
fn time_convert_add_u64_to_u8(rounds: usize) -> (u128, u64) {
    let a = full_u64(10000, 31);
    let mut b = full_u8(10000, 39);
    let start = Instant::now();
    for _ in 0..rounds {
        convert_add_u64_to_u8(black_box(&a), black_box(&mut b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 10000) as u128,
        hash_u8(&b, 14695981039346656037),
    )
}

fn convert_u32_to_u16(a: &[u32], b: &mut [u16]) {
    for i in 0..a.len() {
        b[i] = a[i] as u16;
    }
}
fn time_convert_u32_to_u16(rounds: usize) -> (u128, u64) {
    let a = full_u32(10000, 31);
    let mut b = full_u16(10000, 39);
    let start = Instant::now();
    for _ in 0..rounds {
        convert_u32_to_u16(black_box(&a), black_box(&mut b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 10000) as u128,
        hash_u16(&b, 14695981039346656037),
    )
}

fn convert_add_u32_to_u16(a: &[u32], b: &mut [u16]) {
    for i in 0..a.len() {
        b[i] = b[i].wrapping_add(a[i] as u16);
    }
}
fn time_convert_add_u32_to_u16(rounds: usize) -> (u128, u64) {
    let a = full_u32(10000, 31);
    let mut b = full_u16(10000, 39);
    let start = Instant::now();
    for _ in 0..rounds {
        convert_add_u32_to_u16(black_box(&a), black_box(&mut b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 10000) as u128,
        hash_u16(&b, 14695981039346656037),
    )
}

fn convert_u64_to_u16(a: &[u64], b: &mut [u16]) {
    for i in 0..a.len() {
        b[i] = a[i] as u16;
    }
}
fn time_convert_u64_to_u16(rounds: usize) -> (u128, u64) {
    let a = full_u64(10000, 31);
    let mut b = full_u16(10000, 39);
    let start = Instant::now();
    for _ in 0..rounds {
        convert_u64_to_u16(black_box(&a), black_box(&mut b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 10000) as u128,
        hash_u16(&b, 14695981039346656037),
    )
}

fn convert_add_u64_to_u16(a: &[u64], b: &mut [u16]) {
    for i in 0..a.len() {
        b[i] = b[i].wrapping_add(a[i] as u16);
    }
}
fn time_convert_add_u64_to_u16(rounds: usize) -> (u128, u64) {
    let a = full_u64(10000, 31);
    let mut b = full_u16(10000, 39);
    let start = Instant::now();
    for _ in 0..rounds {
        convert_add_u64_to_u16(black_box(&a), black_box(&mut b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 10000) as u128,
        hash_u16(&b, 14695981039346656037),
    )
}

fn convert_u64_to_u32(a: &[u64], b: &mut [u32]) {
    for i in 0..a.len() {
        b[i] = a[i] as u32;
    }
}
fn time_convert_u64_to_u32(rounds: usize) -> (u128, u64) {
    let a = full_u64(10000, 31);
    let mut b = full_u32(10000, 39);
    let start = Instant::now();
    for _ in 0..rounds {
        convert_u64_to_u32(black_box(&a), black_box(&mut b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 10000) as u128,
        hash_u32(&b, 14695981039346656037),
    )
}

fn convert_add_u64_to_u32(a: &[u64], b: &mut [u32]) {
    for i in 0..a.len() {
        b[i] = b[i].wrapping_add(a[i] as u32);
    }
}
fn time_convert_add_u64_to_u32(rounds: usize) -> (u128, u64) {
    let a = full_u64(10000, 31);
    let mut b = full_u32(10000, 39);
    let start = Instant::now();
    for _ in 0..rounds {
        convert_add_u64_to_u32(black_box(&a), black_box(&mut b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 10000) as u128,
        hash_u32(&b, 14695981039346656037),
    )
}

fn convert_u8_to_u16(a: &[u8], b: &mut [u16]) {
    for i in 0..a.len() {
        b[i] = a[i] as u16;
    }
}
fn time_convert_u8_to_u16(rounds: usize) -> (u128, u64) {
    let a = full_u8(10000, 31);
    let mut b = full_u16(10000, 39);
    let start = Instant::now();
    for _ in 0..rounds {
        convert_u8_to_u16(black_box(&a), black_box(&mut b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 10000) as u128,
        hash_u16(&b, 14695981039346656037),
    )
}

fn convert_add_u8_to_u16(a: &[u8], b: &mut [u16]) {
    for i in 0..a.len() {
        b[i] = b[i].wrapping_add(a[i] as u16);
    }
}
fn time_convert_add_u8_to_u16(rounds: usize) -> (u128, u64) {
    let a = full_u8(10000, 31);
    let mut b = full_u16(10000, 39);
    let start = Instant::now();
    for _ in 0..rounds {
        convert_add_u8_to_u16(black_box(&a), black_box(&mut b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 10000) as u128,
        hash_u16(&b, 14695981039346656037),
    )
}

fn convert_u8_to_u32(a: &[u8], b: &mut [u32]) {
    for i in 0..a.len() {
        b[i] = a[i] as u32;
    }
}
fn time_convert_u8_to_u32(rounds: usize) -> (u128, u64) {
    let a = full_u8(10000, 31);
    let mut b = full_u32(10000, 39);
    let start = Instant::now();
    for _ in 0..rounds {
        convert_u8_to_u32(black_box(&a), black_box(&mut b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 10000) as u128,
        hash_u32(&b, 14695981039346656037),
    )
}

fn convert_add_u8_to_u32(a: &[u8], b: &mut [u32]) {
    for i in 0..a.len() {
        b[i] = b[i].wrapping_add(a[i] as u32);
    }
}
fn time_convert_add_u8_to_u32(rounds: usize) -> (u128, u64) {
    let a = full_u8(10000, 31);
    let mut b = full_u32(10000, 39);
    let start = Instant::now();
    for _ in 0..rounds {
        convert_add_u8_to_u32(black_box(&a), black_box(&mut b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 10000) as u128,
        hash_u32(&b, 14695981039346656037),
    )
}

fn convert_u8_to_u64(a: &[u8], b: &mut [u64]) {
    for i in 0..a.len() {
        b[i] = a[i] as u64;
    }
}
fn time_convert_u8_to_u64(rounds: usize) -> (u128, u64) {
    let a = full_u8(10000, 31);
    let mut b = full_u64(10000, 39);
    let start = Instant::now();
    for _ in 0..rounds {
        convert_u8_to_u64(black_box(&a), black_box(&mut b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 10000) as u128,
        hash_u64(&b, 14695981039346656037),
    )
}

fn convert_add_u8_to_u64(a: &[u8], b: &mut [u64]) {
    for i in 0..a.len() {
        b[i] = b[i].wrapping_add(a[i] as u64);
    }
}
fn time_convert_add_u8_to_u64(rounds: usize) -> (u128, u64) {
    let a = full_u8(10000, 31);
    let mut b = full_u64(10000, 39);
    let start = Instant::now();
    for _ in 0..rounds {
        convert_add_u8_to_u64(black_box(&a), black_box(&mut b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 10000) as u128,
        hash_u64(&b, 14695981039346656037),
    )
}

fn convert_u16_to_u32(a: &[u16], b: &mut [u32]) {
    for i in 0..a.len() {
        b[i] = a[i] as u32;
    }
}
fn time_convert_u16_to_u32(rounds: usize) -> (u128, u64) {
    let a = full_u16(10000, 31);
    let mut b = full_u32(10000, 39);
    let start = Instant::now();
    for _ in 0..rounds {
        convert_u16_to_u32(black_box(&a), black_box(&mut b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 10000) as u128,
        hash_u32(&b, 14695981039346656037),
    )
}

fn convert_add_u16_to_u32(a: &[u16], b: &mut [u32]) {
    for i in 0..a.len() {
        b[i] = b[i].wrapping_add(a[i] as u32);
    }
}
fn time_convert_add_u16_to_u32(rounds: usize) -> (u128, u64) {
    let a = full_u16(10000, 31);
    let mut b = full_u32(10000, 39);
    let start = Instant::now();
    for _ in 0..rounds {
        convert_add_u16_to_u32(black_box(&a), black_box(&mut b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 10000) as u128,
        hash_u32(&b, 14695981039346656037),
    )
}

fn convert_u16_to_u64(a: &[u16], b: &mut [u64]) {
    for i in 0..a.len() {
        b[i] = a[i] as u64;
    }
}
fn time_convert_u16_to_u64(rounds: usize) -> (u128, u64) {
    let a = full_u16(10000, 31);
    let mut b = full_u64(10000, 39);
    let start = Instant::now();
    for _ in 0..rounds {
        convert_u16_to_u64(black_box(&a), black_box(&mut b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 10000) as u128,
        hash_u64(&b, 14695981039346656037),
    )
}

fn convert_add_u16_to_u64(a: &[u16], b: &mut [u64]) {
    for i in 0..a.len() {
        b[i] = b[i].wrapping_add(a[i] as u64);
    }
}
fn time_convert_add_u16_to_u64(rounds: usize) -> (u128, u64) {
    let a = full_u16(10000, 31);
    let mut b = full_u64(10000, 39);
    let start = Instant::now();
    for _ in 0..rounds {
        convert_add_u16_to_u64(black_box(&a), black_box(&mut b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 10000) as u128,
        hash_u64(&b, 14695981039346656037),
    )
}

fn convert_u32_to_u64(a: &[u32], b: &mut [u64]) {
    for i in 0..a.len() {
        b[i] = a[i] as u64;
    }
}
fn time_convert_u32_to_u64(rounds: usize) -> (u128, u64) {
    let a = full_u32(10000, 31);
    let mut b = full_u64(10000, 39);
    let start = Instant::now();
    for _ in 0..rounds {
        convert_u32_to_u64(black_box(&a), black_box(&mut b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 10000) as u128,
        hash_u64(&b, 14695981039346656037),
    )
}

fn convert_add_u32_to_u64(a: &[u32], b: &mut [u64]) {
    for i in 0..a.len() {
        b[i] = b[i].wrapping_add(a[i] as u64);
    }
}
fn time_convert_add_u32_to_u64(rounds: usize) -> (u128, u64) {
    let a = full_u32(10000, 31);
    let mut b = full_u64(10000, 39);
    let start = Instant::now();
    for _ in 0..rounds {
        convert_add_u32_to_u64(black_box(&a), black_box(&mut b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 10000) as u128,
        hash_u64(&b, 14695981039346656037),
    )
}

fn full_u8(n: usize, mut state: u64) -> Vec<u8> {
    (0..n)
        .map(|_| {
            state = next(state);
            state as u8
        })
        .collect()
}

fn tails_add_u8(a: &[u8], b: &[u8], out: &mut [u8], offset: usize, n: usize) {
    for j in 0..n {
        let i = offset + j;
        out[i] = a[i].wrapping_add(b[i]);
    }
}
fn time_tails_add_u8(rounds: usize) -> (u128, u64) {
    let a = full_u8(6048, 37);
    let b = full_u8(6048, 41);
    let mut out = vec![0u8; 6048];
    let start = Instant::now();
    for _ in 0..rounds {
        let mut offset = 0;
        for n in 65..128 {
            tails_add_u8(black_box(&a), black_box(&b), black_box(&mut out), offset, n);
            offset += n;
        }
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 6048) as u128,
        hash_u8(&out, 14695981039346656037),
    )
}

fn tails_sum_u8(a: &[u8]) -> u64 {
    a.iter().map(|&x| u64::from(x)).sum()
}
fn time_tails_sum_u8(rounds: usize) -> (u128, u64) {
    let a = full_u8(6048, 37);
    let mut digest = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let mut offset = 0;
        for n in 65..128 {
            digest = digest.wrapping_add(tails_sum_u8(black_box(&a[offset..offset + n])));
            offset += n;
        }
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 6048) as u128, digest)
}

fn full_u16(n: usize, mut state: u64) -> Vec<u16> {
    (0..n)
        .map(|_| {
            state = next(state);
            state as u16
        })
        .collect()
}

fn tails_add_u16(a: &[u16], b: &[u16], out: &mut [u16], offset: usize, n: usize) {
    for j in 0..n {
        let i = offset + j;
        out[i] = a[i].wrapping_add(b[i]);
    }
}
fn time_tails_add_u16(rounds: usize) -> (u128, u64) {
    let a = full_u16(6048, 37);
    let b = full_u16(6048, 41);
    let mut out = vec![0u16; 6048];
    let start = Instant::now();
    for _ in 0..rounds {
        let mut offset = 0;
        for n in 65..128 {
            tails_add_u16(black_box(&a), black_box(&b), black_box(&mut out), offset, n);
            offset += n;
        }
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 6048) as u128,
        hash_u16(&out, 14695981039346656037),
    )
}

fn tails_sum_u16(a: &[u16]) -> u64 {
    a.iter().map(|&x| u64::from(x)).sum()
}
fn time_tails_sum_u16(rounds: usize) -> (u128, u64) {
    let a = full_u16(6048, 37);
    let mut digest = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let mut offset = 0;
        for n in 65..128 {
            digest = digest.wrapping_add(tails_sum_u16(black_box(&a[offset..offset + n])));
            offset += n;
        }
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 6048) as u128, digest)
}

fn full_u32(n: usize, mut state: u64) -> Vec<u32> {
    (0..n)
        .map(|_| {
            state = next(state);
            state as u32
        })
        .collect()
}

fn tails_add_u32(a: &[u32], b: &[u32], out: &mut [u32], offset: usize, n: usize) {
    for j in 0..n {
        let i = offset + j;
        out[i] = a[i].wrapping_add(b[i]);
    }
}
fn time_tails_add_u32(rounds: usize) -> (u128, u64) {
    let a = full_u32(6048, 37);
    let b = full_u32(6048, 41);
    let mut out = vec![0u32; 6048];
    let start = Instant::now();
    for _ in 0..rounds {
        let mut offset = 0;
        for n in 65..128 {
            tails_add_u32(black_box(&a), black_box(&b), black_box(&mut out), offset, n);
            offset += n;
        }
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 6048) as u128,
        hash_u32(&out, 14695981039346656037),
    )
}

fn tails_sum_u32(a: &[u32]) -> u64 {
    a.iter().map(|&x| u64::from(x)).sum()
}
fn time_tails_sum_u32(rounds: usize) -> (u128, u64) {
    let a = full_u32(6048, 37);
    let mut digest = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let mut offset = 0;
        for n in 65..128 {
            digest = digest.wrapping_add(tails_sum_u32(black_box(&a[offset..offset + n])));
            offset += n;
        }
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 6048) as u128, digest)
}

fn full_u64(n: usize, mut state: u64) -> Vec<u64> {
    (0..n)
        .map(|_| {
            state = next(state);
            state as u64
        })
        .collect()
}

fn interleave_add(a: &[i32], b: &[i32], out: &mut [i32], offset: usize, n: usize) -> u32 {
    for j in 0..n {
        let i = offset + j;
        out[i] = a[i] + b[i];
    }
    0
}

fn time_interleave_add(rounds: usize, lo: usize, end: usize, size: usize) -> (u128, u64) {
    let a = small_i32(size, 47);
    let b = small_i32(size, 48);
    let mut out = small_i32(size, 49);
    let mut digest = 0u64;
    let mut ns = 0u128;
    for _ in 0..rounds {
        let start = Instant::now();
        let mut offset = 0;
        for n in lo..end {
            let part = interleave_add(black_box(&a), black_box(&b), black_box(&mut out), offset, n);
            digest = digest.wrapping_add(u64::from(part));
            offset += n;
        }
        ns += start.elapsed().as_nanos();
    }
    (ns * 1000 / (rounds * size) as u128, hash_i32(&out, digest))
}

fn interleave_total(a: &[i32], offset: usize, n: usize) -> u32 {
    let mut total = 0u32;
    for j in 0..n {
        let i = offset + j;
        total = total.wrapping_add(a[i] as u32);
    }
    total
}

fn time_interleave_total(rounds: usize, lo: usize, end: usize, size: usize) -> (u128, u64) {
    let a = small_i32(size, 47);
    let mut digest = 0u64;
    let mut ns = 0u128;
    for _ in 0..rounds {
        let start = Instant::now();
        let mut offset = 0;
        for n in lo..end {
            let part = interleave_total(black_box(&a), offset, n);
            digest = digest.wrapping_add(u64::from(part));
            offset += n;
        }
        ns += start.elapsed().as_nanos();
    }
    (ns * 1000 / (rounds * size) as u128, digest)
}

fn interleave_mixed_add(
    a: &[i32],
    b: &[i32],
    out: &mut [i32],
    d: &mut [i32],
    e: &mut [i32],
    f: &mut [i32],
    offset: usize,
    n: usize,
) -> u32 {
    for j in 0..n {
        let i = offset + j;
        out[i] = a[i] + b[i];
        d[i] += 1;
        e[i] *= 2;
        f[i] /= 5;
    }
    0
}

fn time_interleave_mixed_add(rounds: usize, lo: usize, end: usize, size: usize) -> (u128, u64) {
    let a = small_i32(size, 47);
    let b = small_i32(size, 48);
    let mut out = small_i32(size, 49);
    let mut d = small_i32(size, 50);
    let mut e = small_i32(size, 51);
    let mut f = small_i32(size, 52);
    let original = e.clone();
    let mut digest = 0u64;
    let mut ns = 0u128;
    for _ in 0..rounds {
        e.copy_from_slice(&original);
        let start = Instant::now();
        let mut offset = 0;
        for n in lo..end {
            let part = interleave_mixed_add(
                black_box(&a),
                black_box(&b),
                black_box(&mut out),
                black_box(&mut d),
                black_box(&mut e),
                black_box(&mut f),
                offset,
                n,
            );
            digest = digest.wrapping_add(u64::from(part));
            offset += n;
        }
        ns += start.elapsed().as_nanos();
    }
    (
        ns * 1000 / (rounds * size) as u128,
        hash_i32(&f, hash_i32(&e, hash_i32(&d, hash_i32(&out, digest)))),
    )
}

fn interleave_mixed_total(
    a: &[i32],
    d: &mut [i32],
    e: &mut [i32],
    f: &mut [i32],
    offset: usize,
    n: usize,
) -> u32 {
    let mut total = 0u32;
    for j in 0..n {
        let i = offset + j;
        total = total.wrapping_add(a[i] as u32);
        d[i] += 1;
        e[i] *= 2;
        f[i] /= 5;
    }
    total
}

fn time_interleave_mixed_total(rounds: usize, lo: usize, end: usize, size: usize) -> (u128, u64) {
    let a = small_i32(size, 47);
    let mut d = small_i32(size, 48);
    let mut e = small_i32(size, 49);
    let mut f = small_i32(size, 50);
    let original = e.clone();
    let mut digest = 0u64;
    let mut ns = 0u128;
    for _ in 0..rounds {
        e.copy_from_slice(&original);
        let start = Instant::now();
        let mut offset = 0;
        for n in lo..end {
            let part = interleave_mixed_total(
                black_box(&a),
                black_box(&mut d),
                black_box(&mut e),
                black_box(&mut f),
                offset,
                n,
            );
            digest = digest.wrapping_add(u64::from(part));
            offset += n;
        }
        ns += start.elapsed().as_nanos();
    }
    (
        ns * 1000 / (rounds * size) as u128,
        hash_i32(&f, hash_i32(&e, hash_i32(&d, digest))),
    )
}

fn slide_sum(data: &mut [u32], width: usize, target: usize, a: usize, b: usize, c: usize) {
    for row in 0..1000 {
        for j in 0..width {
            let i = row + j;
            data[target + i] = data[a + i]
                .wrapping_add(data[b + i])
                .wrapping_add(data[c + i]);
        }
    }
}
fn time_slide(
    rounds: usize,
    width: usize,
    target: usize,
    a: usize,
    b: usize,
    c: usize,
) -> (u128, u64) {
    let mut data = full_u32(4 * width + 1000, 147);
    let start = Instant::now();
    for _ in 0..rounds {
        slide_sum(black_box(&mut data), width, target, a, b, c);
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * width * 1000) as u128,
        hash_u32(&data, 14695981039346656037),
    )
}

fn row_increment_sum(data: &mut [u32]) -> u32 {
    let mut sum = 0u32;
    for row in data.chunks_exact_mut(128) {
        sum = 0;
        for x in row {
            *x = x.wrapping_add(1);
            sum = sum.wrapping_add(*x);
        }
    }
    sum
}
fn time_row_increment_sum(rounds: usize) -> (u128, u64) {
    let mut data = full_u32(16384, 19);
    let mut digest = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        digest = digest.wrapping_add(u64::from(row_increment_sum(black_box(&mut data))));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 16384) as u128,
        hash_u32(&data, digest),
    )
}

fn scores_u8(n: usize, mut state: u64) -> Vec<u8> {
    (0..n)
        .map(|_| {
            state = next(state);
            ((state >> 32) % 101) as u8
        })
        .collect()
}

fn compact_u8(src: &[u8], mask: &[u8], dest: &mut [u8]) {
    let mut j = 0usize;
    for i in 0..src.len() {
        if mask[i] != 0 {
            dest[j] = src[i];
            j += 1;
        }
    }
}
fn time_compact_u8(rounds: usize) -> (u128, u64) {
    let src = scores_u8(8192, 31);
    let mask = scores_u8(8192, 33);
    let mut dest = scores_u8(8192, 35);
    let h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        compact_u8(black_box(&src), black_box(&mask), black_box(&mut dest));
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 8192) as u128, hash_u8(&dest, h))
}

fn expand_u8(src: &[u8], mask: &[u8], dest: &mut [u8]) {
    let mut j = 0usize;
    for i in 0..src.len() {
        if mask[i] != 0 {
            dest[i] = src[j];
            j += 1;
        }
    }
}
fn time_expand_u8(rounds: usize) -> (u128, u64) {
    let src = scores_u8(8192, 31);
    let mask = scores_u8(8192, 33);
    let mut dest = scores_u8(8192, 35);
    let h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        expand_u8(black_box(&src), black_box(&mask), black_box(&mut dest));
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 8192) as u128, hash_u8(&dest, h))
}

fn double_filter_u8(src: &[u8], mask: &[u8], gate: &[u8], dest: &mut [u8]) {
    let mut j = 0usize;
    for i in 0..src.len() {
        if mask[i] != 0 && gate[i] != 0 {
            dest[j] = src[i];
            j += 1;
        }
    }
}
fn time_double_filter_u8(rounds: usize) -> (u128, u64) {
    let src = scores_u8(8192, 31);
    let mask = scores_u8(8192, 33);
    let gate = scores_u8(8192, 35);
    let mut dest = scores_u8(8192, 37);
    let h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        double_filter_u8(
            black_box(&src),
            black_box(&mask),
            black_box(&gate),
            black_box(&mut dest),
        );
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 8192) as u128, hash_u8(&dest, h))
}

fn split_filter_u8(src: &[u8], mask: &[u8], gate: &[u8], dest: &mut [u8], other: &mut [u8]) {
    let mut j = 0usize;
    let mut m = 0usize;
    for i in 0..src.len() {
        if mask[i] != 0 {
            dest[j] = src[i];
            j += 1;
        }
        if gate[i] != 0 {
            other[m] = src[i];
            m += 1;
        }
    }
}
fn time_split_filter_u8(rounds: usize) -> (u128, u64) {
    let src = scores_u8(8192, 31);
    let mask = scores_u8(8192, 33);
    let gate = scores_u8(8192, 35);
    let mut dest = scores_u8(8192, 37);
    let mut other = scores_u8(8192, 39);
    let h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        split_filter_u8(
            black_box(&src),
            black_box(&mask),
            black_box(&gate),
            black_box(&mut dest),
            black_box(&mut other),
        );
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 8192) as u128,
        hash_u8(&other, hash_u8(&dest, h)),
    )
}

fn compact_pair_u8(
    src: &[u8],
    second: &[u8],
    delta: &[u8],
    mask: &[u8],
    dest: &mut [u8],
    other: &mut [u8],
) {
    let mut j = 0usize;
    for i in 0..src.len() {
        if mask[i] != 0 {
            dest[j] = src[i].wrapping_add(delta[j]);
            other[j] = second[i].wrapping_sub(delta[j]);
            j += 1;
        }
    }
}
fn time_compact_pair_u8(rounds: usize) -> (u128, u64) {
    let src = scores_u8(8192, 31);
    let second = scores_u8(8192, 33);
    let delta = scores_u8(8192, 35);
    let mask = scores_u8(8192, 37);
    let mut dest = scores_u8(8192, 39);
    let mut other = scores_u8(8192, 41);
    let h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        compact_pair_u8(
            black_box(&src),
            black_box(&second),
            black_box(&delta),
            black_box(&mask),
            black_box(&mut dest),
            black_box(&mut other),
        );
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 8192) as u128,
        hash_u8(&other, hash_u8(&dest, h)),
    )
}

fn compact_count_u8(src: &[u8], mask: &[u8], dest: &mut [u8]) -> u64 {
    let mut j = 0usize;
    for i in 0..src.len() {
        if mask[i] != 0 {
            dest[j] = src[i];
            j += 1;
        }
    }
    j as u64
}
fn time_compact_count_u8(rounds: usize) -> (u128, u64) {
    let src = scores_u8(8192, 31);
    let mask = scores_u8(8192, 33);
    let mut dest = scores_u8(8192, 35);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        h = h.wrapping_add(compact_count_u8(
            black_box(&src),
            black_box(&mask),
            black_box(&mut dest),
        ));
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 8192) as u128, hash_u8(&dest, h))
}

fn last_high_u8(a: &[u8]) -> u64 {
    let mut x = 101u8;
    for i in 0..a.len() {
        if a[i] > 90 {
            x = a[i];
        }
    }
    (x) as u64
}
fn time_last_high_u8(rounds: usize) -> (u128, u64) {
    let a = scores_u8(8192, 31);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        h = h.wrapping_add(last_high_u8(black_box(&a)));
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 8192) as u128, h)
}

fn last_matching_u8(a: &[u8], b: &[u8]) -> u64 {
    let mut x = 101u8;
    for i in 0..a.len() {
        if a[i] > 90 {
            x = b[i];
        }
    }
    (x) as u64
}
fn time_last_matching_u8(rounds: usize) -> (u128, u64) {
    let a = scores_u8(8192, 31);
    let b = scores_u8(8192, 33);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        h = h.wrapping_add(last_matching_u8(black_box(&a), black_box(&b)));
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 8192) as u128, h)
}

fn last_between_u8(a: &[u8], b: &[u8], c: &[u8]) -> u64 {
    let mut x = 101u8;
    for i in 0..a.len() {
        if c[i] < 90 && a[i] > 90 {
            x = b[i];
        }
    }
    (x) as u64
}
fn time_last_between_u8(rounds: usize) -> (u128, u64) {
    let a = scores_u8(8192, 31);
    let b = scores_u8(8192, 33);
    let c = scores_u8(8192, 35);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        h = h.wrapping_add(last_between_u8(black_box(&a), black_box(&b), black_box(&c)));
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 8192) as u128, h)
}

fn last_quotient_u8(a: &[u8], b: &[u8]) -> u64 {
    let mut x = 101u8;
    for i in 0..a.len() {
        if b[i] > 90 {
            x = (u32::from(a[i]) * 13 / u32::from(b[i])) as u8;
        }
    }
    (x) as u64
}
fn time_last_quotient_u8(rounds: usize) -> (u128, u64) {
    let a = scores_u8(8192, 31);
    let b = scores_u8(8192, 33);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        h = h.wrapping_add(last_quotient_u8(black_box(&a), black_box(&b)));
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 8192) as u128, h)
}

fn last_with_mix_u8(a: &[u8], b: &[u8], mixed: &mut [u8]) -> u64 {
    let mut x = 101u8;
    for i in 0..a.len() {
        mixed[i] = a[i].wrapping_mul(13).wrapping_add(b[i].wrapping_mul(5));
        if a[i] > 90 {
            x = a[i];
        }
    }
    (x) as u64
}
fn time_last_with_mix_u8(rounds: usize) -> (u128, u64) {
    let a = scores_u8(8192, 31);
    let b = scores_u8(8192, 33);
    let mut mixed = scores_u8(8192, 35);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        h = h.wrapping_add(last_with_mix_u8(
            black_box(&a),
            black_box(&b),
            black_box(&mut mixed),
        ));
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 8192) as u128, hash_u8(&mixed, h))
}

fn last_three_u8(a: &[u8], b: &[u8], c: &[u8]) -> u64 {
    let mut x = 101u8;
    let mut y = 101u8;
    let mut z = 101u8;
    for i in 0..a.len() {
        if a[i] > 90 {
            x = a[i];
        }
        if b[i] > 90 {
            y = b[i];
        }
        if c[i] > 90 {
            z = c[i];
        }
    }
    (x ^ y ^ z) as u64
}
fn time_last_three_u8(rounds: usize) -> (u128, u64) {
    let a = scores_u8(8192, 31);
    let b = scores_u8(8192, 33);
    let c = scores_u8(8192, 35);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        h = h.wrapping_add(last_three_u8(black_box(&a), black_box(&b), black_box(&c)));
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 8192) as u128, h)
}

fn last_three_scaled_u8(a: &[u8], b: &[u8], c: &[u8]) -> u64 {
    let mut x = 101u8;
    let mut y = 101u8;
    let mut z = 101u8;
    for i in 0..a.len() {
        if a[i] > 90 {
            x = 7 / a[i];
        }
        if b[i] > 90 {
            y = 4 / b[i];
        }
        if c[i] > 90 {
            z = 10 / c[i];
        }
    }
    (x ^ y ^ z) as u64
}
fn time_last_three_scaled_u8(rounds: usize) -> (u128, u64) {
    let a = scores_u8(8192, 31);
    let b = scores_u8(8192, 33);
    let c = scores_u8(8192, 35);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        h = h.wrapping_add(last_three_scaled_u8(
            black_box(&a),
            black_box(&b),
            black_box(&c),
        ));
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 8192) as u128, h)
}

fn scores_u16(n: usize, mut state: u64) -> Vec<u16> {
    (0..n)
        .map(|_| {
            state = next(state);
            ((state >> 32) % 101) as u16
        })
        .collect()
}

fn compact_u16(src: &[u16], mask: &[u16], dest: &mut [u16]) {
    let mut j = 0usize;
    for i in 0..src.len() {
        if mask[i] != 0 {
            dest[j] = src[i];
            j += 1;
        }
    }
}
fn time_compact_u16(rounds: usize) -> (u128, u64) {
    let src = scores_u16(8192, 31);
    let mask = scores_u16(8192, 33);
    let mut dest = scores_u16(8192, 35);
    let h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        compact_u16(black_box(&src), black_box(&mask), black_box(&mut dest));
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 8192) as u128, hash_u16(&dest, h))
}

fn expand_u16(src: &[u16], mask: &[u16], dest: &mut [u16]) {
    let mut j = 0usize;
    for i in 0..src.len() {
        if mask[i] != 0 {
            dest[i] = src[j];
            j += 1;
        }
    }
}
fn time_expand_u16(rounds: usize) -> (u128, u64) {
    let src = scores_u16(8192, 31);
    let mask = scores_u16(8192, 33);
    let mut dest = scores_u16(8192, 35);
    let h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        expand_u16(black_box(&src), black_box(&mask), black_box(&mut dest));
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 8192) as u128, hash_u16(&dest, h))
}

fn double_filter_u16(src: &[u16], mask: &[u16], gate: &[u16], dest: &mut [u16]) {
    let mut j = 0usize;
    for i in 0..src.len() {
        if mask[i] != 0 && gate[i] != 0 {
            dest[j] = src[i];
            j += 1;
        }
    }
}
fn time_double_filter_u16(rounds: usize) -> (u128, u64) {
    let src = scores_u16(8192, 31);
    let mask = scores_u16(8192, 33);
    let gate = scores_u16(8192, 35);
    let mut dest = scores_u16(8192, 37);
    let h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        double_filter_u16(
            black_box(&src),
            black_box(&mask),
            black_box(&gate),
            black_box(&mut dest),
        );
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 8192) as u128, hash_u16(&dest, h))
}

fn split_filter_u16(src: &[u16], mask: &[u16], gate: &[u16], dest: &mut [u16], other: &mut [u16]) {
    let mut j = 0usize;
    let mut m = 0usize;
    for i in 0..src.len() {
        if mask[i] != 0 {
            dest[j] = src[i];
            j += 1;
        }
        if gate[i] != 0 {
            other[m] = src[i];
            m += 1;
        }
    }
}
fn time_split_filter_u16(rounds: usize) -> (u128, u64) {
    let src = scores_u16(8192, 31);
    let mask = scores_u16(8192, 33);
    let gate = scores_u16(8192, 35);
    let mut dest = scores_u16(8192, 37);
    let mut other = scores_u16(8192, 39);
    let h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        split_filter_u16(
            black_box(&src),
            black_box(&mask),
            black_box(&gate),
            black_box(&mut dest),
            black_box(&mut other),
        );
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 8192) as u128,
        hash_u16(&other, hash_u16(&dest, h)),
    )
}

fn compact_pair_u16(
    src: &[u16],
    second: &[u16],
    delta: &[u16],
    mask: &[u16],
    dest: &mut [u16],
    other: &mut [u16],
) {
    let mut j = 0usize;
    for i in 0..src.len() {
        if mask[i] != 0 {
            dest[j] = src[i].wrapping_add(delta[j]);
            other[j] = second[i].wrapping_sub(delta[j]);
            j += 1;
        }
    }
}
fn time_compact_pair_u16(rounds: usize) -> (u128, u64) {
    let src = scores_u16(8192, 31);
    let second = scores_u16(8192, 33);
    let delta = scores_u16(8192, 35);
    let mask = scores_u16(8192, 37);
    let mut dest = scores_u16(8192, 39);
    let mut other = scores_u16(8192, 41);
    let h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        compact_pair_u16(
            black_box(&src),
            black_box(&second),
            black_box(&delta),
            black_box(&mask),
            black_box(&mut dest),
            black_box(&mut other),
        );
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 8192) as u128,
        hash_u16(&other, hash_u16(&dest, h)),
    )
}

fn compact_count_u16(src: &[u16], mask: &[u16], dest: &mut [u16]) -> u64 {
    let mut j = 0usize;
    for i in 0..src.len() {
        if mask[i] != 0 {
            dest[j] = src[i];
            j += 1;
        }
    }
    j as u64
}
fn time_compact_count_u16(rounds: usize) -> (u128, u64) {
    let src = scores_u16(8192, 31);
    let mask = scores_u16(8192, 33);
    let mut dest = scores_u16(8192, 35);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        h = h.wrapping_add(compact_count_u16(
            black_box(&src),
            black_box(&mask),
            black_box(&mut dest),
        ));
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 8192) as u128, hash_u16(&dest, h))
}

fn scores_i32(n: usize, mut state: u64) -> Vec<i32> {
    (0..n)
        .map(|_| {
            state = next(state);
            ((state >> 32) % 101) as i32
        })
        .collect()
}

fn compact_i32(src: &[i32], mask: &[i32], dest: &mut [i32]) {
    let mut j = 0usize;
    for i in 0..src.len() {
        if mask[i] != 0 {
            dest[j] = src[i];
            j += 1;
        }
    }
}
fn time_compact_i32(rounds: usize) -> (u128, u64) {
    let src = scores_i32(8192, 31);
    let mask = scores_i32(8192, 33);
    let mut dest = scores_i32(8192, 35);
    let h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        compact_i32(black_box(&src), black_box(&mask), black_box(&mut dest));
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 8192) as u128, hash_i32(&dest, h))
}

fn expand_i32(src: &[i32], mask: &[i32], dest: &mut [i32]) {
    let mut j = 0usize;
    for i in 0..src.len() {
        if mask[i] != 0 {
            dest[i] = src[j];
            j += 1;
        }
    }
}
fn time_expand_i32(rounds: usize) -> (u128, u64) {
    let src = scores_i32(8192, 31);
    let mask = scores_i32(8192, 33);
    let mut dest = scores_i32(8192, 35);
    let h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        expand_i32(black_box(&src), black_box(&mask), black_box(&mut dest));
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 8192) as u128, hash_i32(&dest, h))
}

fn double_filter_i32(src: &[i32], mask: &[i32], gate: &[i32], dest: &mut [i32]) {
    let mut j = 0usize;
    for i in 0..src.len() {
        if mask[i] != 0 && gate[i] != 0 {
            dest[j] = src[i];
            j += 1;
        }
    }
}
fn time_double_filter_i32(rounds: usize) -> (u128, u64) {
    let src = scores_i32(8192, 31);
    let mask = scores_i32(8192, 33);
    let gate = scores_i32(8192, 35);
    let mut dest = scores_i32(8192, 37);
    let h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        double_filter_i32(
            black_box(&src),
            black_box(&mask),
            black_box(&gate),
            black_box(&mut dest),
        );
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 8192) as u128, hash_i32(&dest, h))
}

fn split_filter_i32(src: &[i32], mask: &[i32], gate: &[i32], dest: &mut [i32], other: &mut [i32]) {
    let mut j = 0usize;
    let mut m = 0usize;
    for i in 0..src.len() {
        if mask[i] != 0 {
            dest[j] = src[i];
            j += 1;
        }
        if gate[i] != 0 {
            other[m] = src[i];
            m += 1;
        }
    }
}
fn time_split_filter_i32(rounds: usize) -> (u128, u64) {
    let src = scores_i32(8192, 31);
    let mask = scores_i32(8192, 33);
    let gate = scores_i32(8192, 35);
    let mut dest = scores_i32(8192, 37);
    let mut other = scores_i32(8192, 39);
    let h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        split_filter_i32(
            black_box(&src),
            black_box(&mask),
            black_box(&gate),
            black_box(&mut dest),
            black_box(&mut other),
        );
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 8192) as u128,
        hash_i32(&other, hash_i32(&dest, h)),
    )
}

fn compact_pair_i32(
    src: &[i32],
    second: &[i32],
    delta: &[i32],
    mask: &[i32],
    dest: &mut [i32],
    other: &mut [i32],
) {
    let mut j = 0usize;
    for i in 0..src.len() {
        if mask[i] != 0 {
            dest[j] = src[i] + delta[j];
            other[j] = second[i] - delta[j];
            j += 1;
        }
    }
}
fn time_compact_pair_i32(rounds: usize) -> (u128, u64) {
    let src = scores_i32(8192, 31);
    let second = scores_i32(8192, 33);
    let delta = scores_i32(8192, 35);
    let mask = scores_i32(8192, 37);
    let mut dest = scores_i32(8192, 39);
    let mut other = scores_i32(8192, 41);
    let h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        compact_pair_i32(
            black_box(&src),
            black_box(&second),
            black_box(&delta),
            black_box(&mask),
            black_box(&mut dest),
            black_box(&mut other),
        );
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 8192) as u128,
        hash_i32(&other, hash_i32(&dest, h)),
    )
}

fn compact_count_i32(src: &[i32], mask: &[i32], dest: &mut [i32]) -> u64 {
    let mut j = 0usize;
    for i in 0..src.len() {
        if mask[i] != 0 {
            dest[j] = src[i];
            j += 1;
        }
    }
    j as u64
}
fn time_compact_count_i32(rounds: usize) -> (u128, u64) {
    let src = scores_i32(8192, 31);
    let mask = scores_i32(8192, 33);
    let mut dest = scores_i32(8192, 35);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        h = h.wrapping_add(compact_count_i32(
            black_box(&src),
            black_box(&mask),
            black_box(&mut dest),
        ));
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 8192) as u128, hash_i32(&dest, h))
}

fn last_high_i32(a: &[i32]) -> u64 {
    let mut x = 101i32;
    for i in 0..a.len() {
        if a[i] > 75 {
            x = a[i];
        }
    }
    (x) as u64
}
fn time_last_high_i32(rounds: usize) -> (u128, u64) {
    let a = scores_i32(8192, 31);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        h = h.wrapping_add(last_high_i32(black_box(&a)));
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 8192) as u128, h)
}

fn last_matching_i32(a: &[i32], b: &[i32]) -> u64 {
    let mut x = 101i32;
    for i in 0..a.len() {
        if a[i] > 75 {
            x = b[i];
        }
    }
    (x) as u64
}
fn time_last_matching_i32(rounds: usize) -> (u128, u64) {
    let a = scores_i32(8192, 31);
    let b = scores_i32(8192, 33);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        h = h.wrapping_add(last_matching_i32(black_box(&a), black_box(&b)));
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 8192) as u128, h)
}

fn last_between_i32(a: &[i32], b: &[i32], c: &[i32]) -> u64 {
    let mut x = 101i32;
    for i in 0..a.len() {
        if c[i] < 75 && a[i] > 75 {
            x = b[i];
        }
    }
    (x) as u64
}
fn time_last_between_i32(rounds: usize) -> (u128, u64) {
    let a = scores_i32(8192, 31);
    let b = scores_i32(8192, 33);
    let c = scores_i32(8192, 35);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        h = h.wrapping_add(last_between_i32(
            black_box(&a),
            black_box(&b),
            black_box(&c),
        ));
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 8192) as u128, h)
}

fn last_quotient_i32(a: &[i32], b: &[i32]) -> u64 {
    let mut x = 101i32;
    for i in 0..a.len() {
        if b[i] > 75 {
            x = a[i] * 13 / b[i];
        }
    }
    (x) as u64
}
fn time_last_quotient_i32(rounds: usize) -> (u128, u64) {
    let a = scores_i32(8192, 31);
    let b = scores_i32(8192, 33);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        h = h.wrapping_add(last_quotient_i32(black_box(&a), black_box(&b)));
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 8192) as u128, h)
}

fn last_with_mix_i32(a: &[i32], b: &[i32], mixed: &mut [i32]) -> u64 {
    let mut x = 101i32;
    for i in 0..a.len() {
        mixed[i] = a[i] * 13 + b[i] * 5;
        if a[i] > 75 {
            x = a[i];
        }
    }
    (x) as u64
}
fn time_last_with_mix_i32(rounds: usize) -> (u128, u64) {
    let a = scores_i32(8192, 31);
    let b = scores_i32(8192, 33);
    let mut mixed = scores_i32(8192, 35);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        h = h.wrapping_add(last_with_mix_i32(
            black_box(&a),
            black_box(&b),
            black_box(&mut mixed),
        ));
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 8192) as u128, hash_i32(&mixed, h))
}

fn last_three_i32(a: &[i32], b: &[i32], c: &[i32]) -> u64 {
    let mut x = 101i32;
    let mut y = 101i32;
    let mut z = 101i32;
    for i in 0..a.len() {
        if a[i] > 75 {
            x = a[i];
        }
        if b[i] > 75 {
            y = b[i];
        }
        if c[i] > 75 {
            z = c[i];
        }
    }
    (x ^ y ^ z) as u64
}
fn time_last_three_i32(rounds: usize) -> (u128, u64) {
    let a = scores_i32(8192, 31);
    let b = scores_i32(8192, 33);
    let c = scores_i32(8192, 35);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        h = h.wrapping_add(last_three_i32(black_box(&a), black_box(&b), black_box(&c)));
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 8192) as u128, h)
}

fn last_three_scaled_i32(a: &[i32], b: &[i32], c: &[i32]) -> u64 {
    let mut x = 101i32;
    let mut y = 101i32;
    let mut z = 101i32;
    for i in 0..a.len() {
        if a[i] > 75 {
            x = 7 / a[i];
        }
        if b[i] > 75 {
            y = 4 / b[i];
        }
        if c[i] > 75 {
            z = 10 / c[i];
        }
    }
    (x ^ y ^ z) as u64
}
fn time_last_three_scaled_i32(rounds: usize) -> (u128, u64) {
    let a = scores_i32(8192, 31);
    let b = scores_i32(8192, 33);
    let c = scores_i32(8192, 35);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        h = h.wrapping_add(last_three_scaled_i32(
            black_box(&a),
            black_box(&b),
            black_box(&c),
        ));
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 8192) as u128, h)
}

fn scores_i64(n: usize, mut state: u64) -> Vec<i64> {
    (0..n)
        .map(|_| {
            state = next(state);
            ((state >> 32) % 101) as i64
        })
        .collect()
}

fn compact_i64(src: &[i64], mask: &[i64], dest: &mut [i64]) {
    let mut j = 0usize;
    for i in 0..src.len() {
        if mask[i] != 0 {
            dest[j] = src[i];
            j += 1;
        }
    }
}
fn time_compact_i64(rounds: usize) -> (u128, u64) {
    let src = scores_i64(8192, 31);
    let mask = scores_i64(8192, 33);
    let mut dest = scores_i64(8192, 35);
    let h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        compact_i64(black_box(&src), black_box(&mask), black_box(&mut dest));
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 8192) as u128, hash_i64(&dest, h))
}

fn expand_i64(src: &[i64], mask: &[i64], dest: &mut [i64]) {
    let mut j = 0usize;
    for i in 0..src.len() {
        if mask[i] != 0 {
            dest[i] = src[j];
            j += 1;
        }
    }
}
fn time_expand_i64(rounds: usize) -> (u128, u64) {
    let src = scores_i64(8192, 31);
    let mask = scores_i64(8192, 33);
    let mut dest = scores_i64(8192, 35);
    let h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        expand_i64(black_box(&src), black_box(&mask), black_box(&mut dest));
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 8192) as u128, hash_i64(&dest, h))
}

fn double_filter_i64(src: &[i64], mask: &[i64], gate: &[i64], dest: &mut [i64]) {
    let mut j = 0usize;
    for i in 0..src.len() {
        if mask[i] != 0 && gate[i] != 0 {
            dest[j] = src[i];
            j += 1;
        }
    }
}
fn time_double_filter_i64(rounds: usize) -> (u128, u64) {
    let src = scores_i64(8192, 31);
    let mask = scores_i64(8192, 33);
    let gate = scores_i64(8192, 35);
    let mut dest = scores_i64(8192, 37);
    let h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        double_filter_i64(
            black_box(&src),
            black_box(&mask),
            black_box(&gate),
            black_box(&mut dest),
        );
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 8192) as u128, hash_i64(&dest, h))
}

fn split_filter_i64(src: &[i64], mask: &[i64], gate: &[i64], dest: &mut [i64], other: &mut [i64]) {
    let mut j = 0usize;
    let mut m = 0usize;
    for i in 0..src.len() {
        if mask[i] != 0 {
            dest[j] = src[i];
            j += 1;
        }
        if gate[i] != 0 {
            other[m] = src[i];
            m += 1;
        }
    }
}
fn time_split_filter_i64(rounds: usize) -> (u128, u64) {
    let src = scores_i64(8192, 31);
    let mask = scores_i64(8192, 33);
    let gate = scores_i64(8192, 35);
    let mut dest = scores_i64(8192, 37);
    let mut other = scores_i64(8192, 39);
    let h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        split_filter_i64(
            black_box(&src),
            black_box(&mask),
            black_box(&gate),
            black_box(&mut dest),
            black_box(&mut other),
        );
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 8192) as u128,
        hash_i64(&other, hash_i64(&dest, h)),
    )
}

fn compact_pair_i64(
    src: &[i64],
    second: &[i64],
    delta: &[i64],
    mask: &[i64],
    dest: &mut [i64],
    other: &mut [i64],
) {
    let mut j = 0usize;
    for i in 0..src.len() {
        if mask[i] != 0 {
            dest[j] = src[i] + delta[j];
            other[j] = second[i] - delta[j];
            j += 1;
        }
    }
}
fn time_compact_pair_i64(rounds: usize) -> (u128, u64) {
    let src = scores_i64(8192, 31);
    let second = scores_i64(8192, 33);
    let delta = scores_i64(8192, 35);
    let mask = scores_i64(8192, 37);
    let mut dest = scores_i64(8192, 39);
    let mut other = scores_i64(8192, 41);
    let h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        compact_pair_i64(
            black_box(&src),
            black_box(&second),
            black_box(&delta),
            black_box(&mask),
            black_box(&mut dest),
            black_box(&mut other),
        );
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 8192) as u128,
        hash_i64(&other, hash_i64(&dest, h)),
    )
}

fn compact_count_i64(src: &[i64], mask: &[i64], dest: &mut [i64]) -> u64 {
    let mut j = 0usize;
    for i in 0..src.len() {
        if mask[i] != 0 {
            dest[j] = src[i];
            j += 1;
        }
    }
    j as u64
}
fn time_compact_count_i64(rounds: usize) -> (u128, u64) {
    let src = scores_i64(8192, 31);
    let mask = scores_i64(8192, 33);
    let mut dest = scores_i64(8192, 35);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        h = h.wrapping_add(compact_count_i64(
            black_box(&src),
            black_box(&mask),
            black_box(&mut dest),
        ));
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 8192) as u128, hash_i64(&dest, h))
}

fn last_high_i64(a: &[i64]) -> u64 {
    let mut x = 101i64;
    for i in 0..a.len() {
        if a[i] > 60 {
            x = a[i];
        }
    }
    (x) as u64
}
fn time_last_high_i64(rounds: usize) -> (u128, u64) {
    let a = scores_i64(8192, 31);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        h = h.wrapping_add(last_high_i64(black_box(&a)));
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 8192) as u128, h)
}

fn last_matching_i64(a: &[i64], b: &[i64]) -> u64 {
    let mut x = 101i64;
    for i in 0..a.len() {
        if a[i] > 60 {
            x = b[i];
        }
    }
    (x) as u64
}
fn time_last_matching_i64(rounds: usize) -> (u128, u64) {
    let a = scores_i64(8192, 31);
    let b = scores_i64(8192, 33);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        h = h.wrapping_add(last_matching_i64(black_box(&a), black_box(&b)));
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 8192) as u128, h)
}

fn last_between_i64(a: &[i64], b: &[i64], c: &[i64]) -> u64 {
    let mut x = 101i64;
    for i in 0..a.len() {
        if c[i] < 60 && a[i] > 60 {
            x = b[i];
        }
    }
    (x) as u64
}
fn time_last_between_i64(rounds: usize) -> (u128, u64) {
    let a = scores_i64(8192, 31);
    let b = scores_i64(8192, 33);
    let c = scores_i64(8192, 35);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        h = h.wrapping_add(last_between_i64(
            black_box(&a),
            black_box(&b),
            black_box(&c),
        ));
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 8192) as u128, h)
}

fn last_quotient_i64(a: &[i64], b: &[i64]) -> u64 {
    let mut x = 101i64;
    for i in 0..a.len() {
        if b[i] > 60 {
            x = a[i] * 13 / b[i];
        }
    }
    (x) as u64
}
fn time_last_quotient_i64(rounds: usize) -> (u128, u64) {
    let a = scores_i64(8192, 31);
    let b = scores_i64(8192, 33);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        h = h.wrapping_add(last_quotient_i64(black_box(&a), black_box(&b)));
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 8192) as u128, h)
}

fn last_with_mix_i64(a: &[i64], b: &[i64], mixed: &mut [i64]) -> u64 {
    let mut x = 101i64;
    for i in 0..a.len() {
        mixed[i] = a[i] * 13 + b[i] * 5;
        if a[i] > 60 {
            x = a[i];
        }
    }
    (x) as u64
}
fn time_last_with_mix_i64(rounds: usize) -> (u128, u64) {
    let a = scores_i64(8192, 31);
    let b = scores_i64(8192, 33);
    let mut mixed = scores_i64(8192, 35);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        h = h.wrapping_add(last_with_mix_i64(
            black_box(&a),
            black_box(&b),
            black_box(&mut mixed),
        ));
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 8192) as u128, hash_i64(&mixed, h))
}

fn last_three_i64(a: &[i64], b: &[i64], c: &[i64]) -> u64 {
    let mut x = 101i64;
    let mut y = 101i64;
    let mut z = 101i64;
    for i in 0..a.len() {
        if a[i] > 60 {
            x = a[i];
        }
        if b[i] > 60 {
            y = b[i];
        }
        if c[i] > 60 {
            z = c[i];
        }
    }
    (x ^ y ^ z) as u64
}
fn time_last_three_i64(rounds: usize) -> (u128, u64) {
    let a = scores_i64(8192, 31);
    let b = scores_i64(8192, 33);
    let c = scores_i64(8192, 35);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        h = h.wrapping_add(last_three_i64(black_box(&a), black_box(&b), black_box(&c)));
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 8192) as u128, h)
}

fn last_three_scaled_i64(a: &[i64], b: &[i64], c: &[i64]) -> u64 {
    let mut x = 101i64;
    let mut y = 101i64;
    let mut z = 101i64;
    for i in 0..a.len() {
        if a[i] > 60 {
            x = 7 / a[i];
        }
        if b[i] > 60 {
            y = 4 / b[i];
        }
        if c[i] > 60 {
            z = 10 / c[i];
        }
    }
    (x ^ y ^ z) as u64
}
fn time_last_three_scaled_i64(rounds: usize) -> (u128, u64) {
    let a = scores_i64(8192, 31);
    let b = scores_i64(8192, 33);
    let c = scores_i64(8192, 35);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        h = h.wrapping_add(last_three_scaled_i64(
            black_box(&a),
            black_box(&b),
            black_box(&c),
        ));
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 8192) as u128, h)
}

fn scores_f32(n: usize, mut state: u64) -> Vec<f32> {
    (0..n)
        .map(|_| {
            state = next(state);
            ((state >> 32) % 101) as f32
        })
        .collect()
}

fn compact_f32(src: &[f32], mask: &[f32], dest: &mut [f32]) {
    let mut j = 0usize;
    for i in 0..src.len() {
        if mask[i] != 0.0 {
            dest[j] = src[i];
            j += 1;
        }
    }
}
fn time_compact_f32(rounds: usize) -> (u128, u64) {
    let src = scores_f32(8192, 31);
    let mask = scores_f32(8192, 33);
    let mut dest = scores_f32(8192, 35);
    let h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        compact_f32(black_box(&src), black_box(&mask), black_box(&mut dest));
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 8192) as u128, hash_f32(&dest, h))
}

fn expand_f32(src: &[f32], mask: &[f32], dest: &mut [f32]) {
    let mut j = 0usize;
    for i in 0..src.len() {
        if mask[i] != 0.0 {
            dest[i] = src[j];
            j += 1;
        }
    }
}
fn time_expand_f32(rounds: usize) -> (u128, u64) {
    let src = scores_f32(8192, 31);
    let mask = scores_f32(8192, 33);
    let mut dest = scores_f32(8192, 35);
    let h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        expand_f32(black_box(&src), black_box(&mask), black_box(&mut dest));
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 8192) as u128, hash_f32(&dest, h))
}

fn double_filter_f32(src: &[f32], mask: &[f32], gate: &[f32], dest: &mut [f32]) {
    let mut j = 0usize;
    for i in 0..src.len() {
        if mask[i] != 0.0 && gate[i] != 0.0 {
            dest[j] = src[i];
            j += 1;
        }
    }
}
fn time_double_filter_f32(rounds: usize) -> (u128, u64) {
    let src = scores_f32(8192, 31);
    let mask = scores_f32(8192, 33);
    let gate = scores_f32(8192, 35);
    let mut dest = scores_f32(8192, 37);
    let h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        double_filter_f32(
            black_box(&src),
            black_box(&mask),
            black_box(&gate),
            black_box(&mut dest),
        );
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 8192) as u128, hash_f32(&dest, h))
}

fn split_filter_f32(src: &[f32], mask: &[f32], gate: &[f32], dest: &mut [f32], other: &mut [f32]) {
    let mut j = 0usize;
    let mut m = 0usize;
    for i in 0..src.len() {
        if mask[i] != 0.0 {
            dest[j] = src[i];
            j += 1;
        }
        if gate[i] != 0.0 {
            other[m] = src[i];
            m += 1;
        }
    }
}
fn time_split_filter_f32(rounds: usize) -> (u128, u64) {
    let src = scores_f32(8192, 31);
    let mask = scores_f32(8192, 33);
    let gate = scores_f32(8192, 35);
    let mut dest = scores_f32(8192, 37);
    let mut other = scores_f32(8192, 39);
    let h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        split_filter_f32(
            black_box(&src),
            black_box(&mask),
            black_box(&gate),
            black_box(&mut dest),
            black_box(&mut other),
        );
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 8192) as u128,
        hash_f32(&other, hash_f32(&dest, h)),
    )
}

fn compact_pair_f32(
    src: &[f32],
    second: &[f32],
    delta: &[f32],
    mask: &[f32],
    dest: &mut [f32],
    other: &mut [f32],
) {
    let mut j = 0usize;
    for i in 0..src.len() {
        if mask[i] != 0.0 {
            dest[j] = src[i] + delta[j];
            other[j] = second[i] - delta[j];
            j += 1;
        }
    }
}
fn time_compact_pair_f32(rounds: usize) -> (u128, u64) {
    let src = scores_f32(8192, 31);
    let second = scores_f32(8192, 33);
    let delta = scores_f32(8192, 35);
    let mask = scores_f32(8192, 37);
    let mut dest = scores_f32(8192, 39);
    let mut other = scores_f32(8192, 41);
    let h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        compact_pair_f32(
            black_box(&src),
            black_box(&second),
            black_box(&delta),
            black_box(&mask),
            black_box(&mut dest),
            black_box(&mut other),
        );
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 8192) as u128,
        hash_f32(&other, hash_f32(&dest, h)),
    )
}

fn compact_count_f32(src: &[f32], mask: &[f32], dest: &mut [f32]) -> u64 {
    let mut j = 0usize;
    for i in 0..src.len() {
        if mask[i] != 0.0 {
            dest[j] = src[i];
            j += 1;
        }
    }
    j as u64
}
fn time_compact_count_f32(rounds: usize) -> (u128, u64) {
    let src = scores_f32(8192, 31);
    let mask = scores_f32(8192, 33);
    let mut dest = scores_f32(8192, 35);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        h = h.wrapping_add(compact_count_f32(
            black_box(&src),
            black_box(&mask),
            black_box(&mut dest),
        ));
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 8192) as u128, hash_f32(&dest, h))
}

fn scores_f64(n: usize, mut state: u64) -> Vec<f64> {
    (0..n)
        .map(|_| {
            state = next(state);
            ((state >> 32) % 101) as f64
        })
        .collect()
}

fn compact_f64(src: &[f64], mask: &[f64], dest: &mut [f64]) {
    let mut j = 0usize;
    for i in 0..src.len() {
        if mask[i] != 0.0 {
            dest[j] = src[i];
            j += 1;
        }
    }
}
fn time_compact_f64(rounds: usize) -> (u128, u64) {
    let src = scores_f64(8192, 31);
    let mask = scores_f64(8192, 33);
    let mut dest = scores_f64(8192, 35);
    let h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        compact_f64(black_box(&src), black_box(&mask), black_box(&mut dest));
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 8192) as u128, hash_f64(&dest, h))
}

fn expand_f64(src: &[f64], mask: &[f64], dest: &mut [f64]) {
    let mut j = 0usize;
    for i in 0..src.len() {
        if mask[i] != 0.0 {
            dest[i] = src[j];
            j += 1;
        }
    }
}
fn time_expand_f64(rounds: usize) -> (u128, u64) {
    let src = scores_f64(8192, 31);
    let mask = scores_f64(8192, 33);
    let mut dest = scores_f64(8192, 35);
    let h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        expand_f64(black_box(&src), black_box(&mask), black_box(&mut dest));
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 8192) as u128, hash_f64(&dest, h))
}

fn double_filter_f64(src: &[f64], mask: &[f64], gate: &[f64], dest: &mut [f64]) {
    let mut j = 0usize;
    for i in 0..src.len() {
        if mask[i] != 0.0 && gate[i] != 0.0 {
            dest[j] = src[i];
            j += 1;
        }
    }
}
fn time_double_filter_f64(rounds: usize) -> (u128, u64) {
    let src = scores_f64(8192, 31);
    let mask = scores_f64(8192, 33);
    let gate = scores_f64(8192, 35);
    let mut dest = scores_f64(8192, 37);
    let h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        double_filter_f64(
            black_box(&src),
            black_box(&mask),
            black_box(&gate),
            black_box(&mut dest),
        );
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 8192) as u128, hash_f64(&dest, h))
}

fn split_filter_f64(src: &[f64], mask: &[f64], gate: &[f64], dest: &mut [f64], other: &mut [f64]) {
    let mut j = 0usize;
    let mut m = 0usize;
    for i in 0..src.len() {
        if mask[i] != 0.0 {
            dest[j] = src[i];
            j += 1;
        }
        if gate[i] != 0.0 {
            other[m] = src[i];
            m += 1;
        }
    }
}
fn time_split_filter_f64(rounds: usize) -> (u128, u64) {
    let src = scores_f64(8192, 31);
    let mask = scores_f64(8192, 33);
    let gate = scores_f64(8192, 35);
    let mut dest = scores_f64(8192, 37);
    let mut other = scores_f64(8192, 39);
    let h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        split_filter_f64(
            black_box(&src),
            black_box(&mask),
            black_box(&gate),
            black_box(&mut dest),
            black_box(&mut other),
        );
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 8192) as u128,
        hash_f64(&other, hash_f64(&dest, h)),
    )
}

fn compact_pair_f64(
    src: &[f64],
    second: &[f64],
    delta: &[f64],
    mask: &[f64],
    dest: &mut [f64],
    other: &mut [f64],
) {
    let mut j = 0usize;
    for i in 0..src.len() {
        if mask[i] != 0.0 {
            dest[j] = src[i] + delta[j];
            other[j] = second[i] - delta[j];
            j += 1;
        }
    }
}
fn time_compact_pair_f64(rounds: usize) -> (u128, u64) {
    let src = scores_f64(8192, 31);
    let second = scores_f64(8192, 33);
    let delta = scores_f64(8192, 35);
    let mask = scores_f64(8192, 37);
    let mut dest = scores_f64(8192, 39);
    let mut other = scores_f64(8192, 41);
    let h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        compact_pair_f64(
            black_box(&src),
            black_box(&second),
            black_box(&delta),
            black_box(&mask),
            black_box(&mut dest),
            black_box(&mut other),
        );
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 8192) as u128,
        hash_f64(&other, hash_f64(&dest, h)),
    )
}

fn compact_count_f64(src: &[f64], mask: &[f64], dest: &mut [f64]) -> u64 {
    let mut j = 0usize;
    for i in 0..src.len() {
        if mask[i] != 0.0 {
            dest[j] = src[i];
            j += 1;
        }
    }
    j as u64
}
fn time_compact_count_f64(rounds: usize) -> (u128, u64) {
    let src = scores_f64(8192, 31);
    let mask = scores_f64(8192, 33);
    let mut dest = scores_f64(8192, 35);
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        h = h.wrapping_add(compact_count_f64(
            black_box(&src),
            black_box(&mask),
            black_box(&mut dest),
        ));
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * 8192) as u128, hash_f64(&dest, h))
}

fn start_rows_u32(a: &[u32], offset: usize, n: usize) -> u32 {
    let mut total = 0u32;
    for row in 0..8 {
        let base = offset + row * n;
        for i in 0..n {
            total = total.wrapping_add(a[base + i]);
        }
    }
    total
}
fn time_start_rows_u32(rounds: usize, n: usize) -> (u128, u64) {
    let size = n * 8;
    let a = small_u32(16 * size, 71);
    let mut slot = 0;
    let mut digest = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let value = start_rows_u32(black_box(&a), slot * size, n) as u64;
        digest = digest.wrapping_add(value);
        slot = (slot + 1 + (value as usize & 1)) % 16;
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * size) as u128, digest)
}

fn start_zero_u32(a: &[u32], offset: usize, n: usize) -> u32 {
    let mut total = 0u32;
    let base = offset;
    for i in 0..n {
        total = total.wrapping_add(a[base + i]);
    }
    total
}
fn time_start_zero_u32(rounds: usize, n: usize) -> (u128, u64) {
    let size = n * 1;
    let a = small_u32(16 * size, 71);
    let mut slot = 0;
    let mut digest = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let value = start_zero_u32(black_box(&a), slot * size, n) as u64;
        digest = digest.wrapping_add(value);
        slot = (slot + 1 + (value as usize & 1)) % 16;
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * size) as u128, digest)
}

fn start_loaded_u32(a: &[u32], offset: usize, n: usize, seed: &[u32]) -> u32 {
    let mut total = seed[0];
    let base = offset;
    for i in 0..n {
        total = total.wrapping_add(a[base + i]);
    }
    total
}
fn time_start_loaded_u32(rounds: usize, n: usize) -> (u128, u64) {
    let size = n * 1;
    let a = small_u32(16 * size, 71);
    let seed = [3u32];
    let mut slot = 0;
    let mut digest = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let value = start_loaded_u32(black_box(&a), slot * size, n, black_box(&seed)) as u64;
        digest = digest.wrapping_add(value);
        slot = (slot + 1 + (value as usize & 1)) % 16;
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * size) as u128, digest)
}

fn start_rows_f32(a: &[f32], offset: usize, n: usize) -> f32 {
    let mut total = 0.0f32;
    for row in 0..8 {
        let base = offset + row * n;
        for i in 0..n {
            total += a[base + i];
        }
    }
    total
}
fn time_start_rows_f32(rounds: usize, n: usize) -> (u128, u64) {
    let size = n * 8;
    let a: Vec<_> = small_u32(16 * size, 71)
        .into_iter()
        .map(|x| x as f32)
        .collect();
    let mut slot = 0;
    let mut digest = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let value = start_rows_f32(black_box(&a), slot * size, n) as u64;
        digest = digest.wrapping_add(value);
        slot = (slot + 1 + (value as usize & 1)) % 16;
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * size) as u128, digest)
}

fn start_zero_f32(a: &[f32], offset: usize, n: usize) -> f32 {
    let mut total = 0.0f32;
    let base = offset;
    for i in 0..n {
        total += a[base + i];
    }
    total
}
fn time_start_zero_f32(rounds: usize, n: usize) -> (u128, u64) {
    let size = n * 1;
    let a: Vec<_> = small_u32(16 * size, 71)
        .into_iter()
        .map(|x| x as f32)
        .collect();
    let mut slot = 0;
    let mut digest = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let value = start_zero_f32(black_box(&a), slot * size, n) as u64;
        digest = digest.wrapping_add(value);
        slot = (slot + 1 + (value as usize & 1)) % 16;
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * size) as u128, digest)
}

fn start_loaded_f32(a: &[f32], offset: usize, n: usize, seed: &[f32]) -> f32 {
    let mut total = seed[0];
    let base = offset;
    for i in 0..n {
        total += a[base + i];
    }
    total
}
fn time_start_loaded_f32(rounds: usize, n: usize) -> (u128, u64) {
    let size = n * 1;
    let a: Vec<_> = small_u32(16 * size, 71)
        .into_iter()
        .map(|x| x as f32)
        .collect();
    let seed = [3.0f32];
    let mut slot = 0;
    let mut digest = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let value = start_loaded_f32(black_box(&a), slot * size, n, black_box(&seed)) as u64;
        digest = digest.wrapping_add(value);
        slot = (slot + 1 + (value as usize & 1)) % 16;
    }
    let ns = start.elapsed().as_nanos();
    (ns * 1000 / (rounds * size) as u128, digest)
}

fn lanes4_divide_i32_i32_at(a: &[i32], b: &[i32], out: &mut [i32], i: usize) {
    out[i] = a[i] / b[i];
    out[i + 1] = a[i + 1] / b[i + 1];
    out[i + 2] = a[i + 2] / b[i + 2];
    out[i + 3] = a[i + 3] / b[i + 3];
}

fn lanes4_divide_i32_i32(a: &[i32], b: &[i32], out: &mut [i32]) {
    for block in 0..out.len() / 4 {
        lanes4_divide_i32_i32_at(a, b, out, block * 4);
    }
}

fn lanes_i32_i32_to_i32(
    rounds: usize,
    n: usize,
    apply: fn(&[i32], &[i32], &mut [i32]),
) -> (u128, u64) {
    let mut state = 37u64;
    let a: Vec<i32> = (0..n)
        .map(|_| {
            state = next(state);
            (state | 16) as i32
        })
        .collect();
    let mut state = 45u64;
    let b: Vec<i32> = (0..n)
        .map(|_| {
            state = next(state);
            (state | 16) as i32
        })
        .collect();
    let mut out = vec![0i32; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&b), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_i32(&out, 14695981039346656037),
    )
}

fn lanes4_divide_u32_u32_at(a: &[u32], b: &[u32], out: &mut [u32], i: usize) {
    out[i] = a[i] / b[i];
    out[i + 1] = a[i + 1] / b[i + 1];
    out[i + 2] = a[i + 2] / b[i + 2];
    out[i + 3] = a[i + 3] / b[i + 3];
}

fn lanes4_divide_u32_u32(a: &[u32], b: &[u32], out: &mut [u32]) {
    for block in 0..out.len() / 4 {
        lanes4_divide_u32_u32_at(a, b, out, block * 4);
    }
}

fn lanes_u32_u32_to_u32(
    rounds: usize,
    n: usize,
    apply: fn(&[u32], &[u32], &mut [u32]),
) -> (u128, u64) {
    let mut state = 37u64;
    let a: Vec<u32> = (0..n)
        .map(|_| {
            state = next(state);
            (state | 16) as u32
        })
        .collect();
    let mut state = 45u64;
    let b: Vec<u32> = (0..n)
        .map(|_| {
            state = next(state);
            (state | 16) as u32
        })
        .collect();
    let mut out = vec![0u32; n];
    let start = Instant::now();
    for _ in 0..rounds {
        apply(black_box(&a), black_box(&b), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * n) as u128,
        hash_u32(&out, 14695981039346656037),
    )
}

fn column_sums_f32(values: &[f32], sums: &mut [f32]) {
    sums.fill(0.0);
    for row in values.chunks_exact(4) {
        for j in 0..4 {
            sums[j] += row[j];
        }
    }
}
fn time_column_sums_f32(rounds: usize) -> (u128, u64) {
    let values = samples_f32(400, 19, 0);
    let mut sums = vec![0.0f32; 4];
    let start = Instant::now();
    for _ in 0..rounds {
        column_sums_f32(black_box(&values), black_box(&mut sums));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 400) as u128,
        hash_f32(&sums, 14695981039346656037),
    )
}

fn column_sums_f64(values: &[f64], sums: &mut [f64]) {
    sums.fill(0.0);
    for row in values.chunks_exact(8) {
        for j in 0..8 {
            sums[j] += row[j];
        }
    }
}
fn time_column_sums_f64(rounds: usize) -> (u128, u64) {
    let values = samples_f64(800, 19, 0);
    let mut sums = vec![0.0f64; 8];
    let start = Instant::now();
    for _ in 0..rounds {
        column_sums_f64(black_box(&values), black_box(&mut sums));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 800) as u128,
        hash_f64(&sums, 14695981039346656037),
    )
}

fn spread_0001_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i + 0] = a[i + 0];
    out[i + 1] = 0.0;
    out[i + 2] = 0.0;
    out[i + 3] = 0.0;
}

fn spread_0001(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        spread_0001_at(a, out, block * 4);
    }
}

fn spread_0010_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i + 0] = 0.0;
    out[i + 1] = a[i + 0];
    out[i + 2] = 0.0;
    out[i + 3] = 0.0;
}

fn spread_0010(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        spread_0010_at(a, out, block * 4);
    }
}

fn spread_0011_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i + 0] = a[i + 0];
    out[i + 1] = a[i + 1];
    out[i + 2] = 0.0;
    out[i + 3] = 0.0;
}

fn spread_0011(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        spread_0011_at(a, out, block * 4);
    }
}

fn spread_0100_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i + 0] = 0.0;
    out[i + 1] = 0.0;
    out[i + 2] = a[i + 0];
    out[i + 3] = 0.0;
}

fn spread_0100(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        spread_0100_at(a, out, block * 4);
    }
}

fn spread_0101_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i + 0] = a[i + 0];
    out[i + 1] = 0.0;
    out[i + 2] = a[i + 1];
    out[i + 3] = 0.0;
}

fn spread_0101(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        spread_0101_at(a, out, block * 4);
    }
}

fn spread_0110_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i + 0] = 0.0;
    out[i + 1] = a[i + 0];
    out[i + 2] = a[i + 1];
    out[i + 3] = 0.0;
}

fn spread_0110(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        spread_0110_at(a, out, block * 4);
    }
}

fn spread_0111_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i + 0] = a[i + 0];
    out[i + 1] = a[i + 1];
    out[i + 2] = a[i + 2];
    out[i + 3] = 0.0;
}

fn spread_0111(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        spread_0111_at(a, out, block * 4);
    }
}

fn spread_1000_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i + 0] = 0.0;
    out[i + 1] = 0.0;
    out[i + 2] = 0.0;
    out[i + 3] = a[i + 0];
}

fn spread_1000(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        spread_1000_at(a, out, block * 4);
    }
}

fn spread_1001_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i + 0] = a[i + 0];
    out[i + 1] = 0.0;
    out[i + 2] = 0.0;
    out[i + 3] = a[i + 1];
}

fn spread_1001(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        spread_1001_at(a, out, block * 4);
    }
}

fn spread_1010_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i + 0] = 0.0;
    out[i + 1] = a[i + 0];
    out[i + 2] = 0.0;
    out[i + 3] = a[i + 1];
}

fn spread_1010(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        spread_1010_at(a, out, block * 4);
    }
}

fn spread_1011_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i + 0] = a[i + 0];
    out[i + 1] = a[i + 1];
    out[i + 2] = 0.0;
    out[i + 3] = a[i + 2];
}

fn spread_1011(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        spread_1011_at(a, out, block * 4);
    }
}

fn spread_1100_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i + 0] = 0.0;
    out[i + 1] = 0.0;
    out[i + 2] = a[i + 0];
    out[i + 3] = a[i + 1];
}

fn spread_1100(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        spread_1100_at(a, out, block * 4);
    }
}

fn spread_1101_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i + 0] = a[i + 0];
    out[i + 1] = 0.0;
    out[i + 2] = a[i + 1];
    out[i + 3] = a[i + 2];
}

fn spread_1101(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        spread_1101_at(a, out, block * 4);
    }
}

fn spread_1110_at(a: &[f32], out: &mut [f32], i: usize) {
    out[i + 0] = 0.0;
    out[i + 1] = a[i + 0];
    out[i + 2] = a[i + 1];
    out[i + 3] = a[i + 2];
}

fn spread_1110(a: &[f32], out: &mut [f32]) {
    for block in 0..out.len() / 4 {
        spread_1110_at(a, out, block * 4);
    }
}

fn splat_square(a: &[f32], out: &mut [f32]) {
    for i in 0..1024 {
        let x = a[3 * i];
        out[16 * i + 0] = x;
        out[16 * i + 1] = x;
        out[16 * i + 2] = x;
        out[16 * i + 3] = x;
        out[16 * i + 4] = x * x;
        out[16 * i + 5] = x * x;
        out[16 * i + 6] = x * x;
        out[16 * i + 7] = x * x;
        out[16 * i + 8] = x;
        out[16 * i + 9] = x;
        out[16 * i + 10] = 0.0;
        out[16 * i + 11] = 0.0;
        out[16 * i + 12] = x + x;
        out[16 * i + 13] = x + x;
        out[16 * i + 14] = 0.0;
        out[16 * i + 15] = 0.0;
    }
}
fn time_splat_square(rounds: usize) -> (u128, u64) {
    let a = samples_f32(3072, 55, 0);
    let mut out = vec![0.0f32; 16384];
    let start = Instant::now();
    for _ in 0..rounds {
        splat_square(black_box(&a), black_box(&mut out));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 1024) as u128,
        hash_f32(&out, 14695981039346656037),
    )
}

fn mixed_splats(a: &[f32], out: &mut [f32], b: &[f64], wide: &mut [f64]) {
    for i in 0..1024 {
        let x = a[3 * i];
        let y = a[3 * i + 1];
        let z = a[3 * i + 2];
        let u = b[2 * i];
        let v = b[2 * i + 1];
        out[16 * i + 0] = x * x;
        out[16 * i + 1] = x * x;
        out[16 * i + 2] = x * x;
        out[16 * i + 3] = x * x;
        out[16 * i + 4] = x + x;
        out[16 * i + 5] = x + x;
        out[16 * i + 6] = 0.0;
        out[16 * i + 7] = 0.0;
        out[16 * i + 8] = x + x;
        out[16 * i + 9] = x + x;
        out[16 * i + 10] = y + y;
        out[16 * i + 11] = y + y;
        out[16 * i + 12] = y + y;
        out[16 * i + 13] = y + y;
        out[16 * i + 14] = z + z;
        out[16 * i + 15] = z + z;
        wide[4 * i + 0] = u + u;
        wide[4 * i + 1] = u + u;
        wide[4 * i + 2] = u + u;
        wide[4 * i + 3] = v + v;
    }
}
fn time_mixed_splats(rounds: usize) -> (u128, u64) {
    let a = samples_f32(3072, 55, 0);
    let mut out = vec![0.0f32; 16384];
    let b = samples_f64(2048, 39, 0);
    let mut wide = vec![0.0f64; 4096];
    let start = Instant::now();
    for _ in 0..rounds {
        mixed_splats(
            black_box(&a),
            black_box(&mut out),
            black_box(&b),
            black_box(&mut wide),
        );
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 1024) as u128,
        hash_f64(&wide, hash_f32(&out, 14695981039346656037)),
    )
}

fn lag_sum_1(b: &mut [u32]) {
    let mut x = 33u32;
    for i in 0..b.len() {
        let j: u32 = i as u32;
        b[i] = x + j;
        x = j;
    }
}
fn time_lag_sum_1(rounds: usize) -> (u128, u64) {
    let mut b = vec![0u32; 8192];
    let start = Instant::now();
    for _ in 0..rounds {
        lag_sum_1(black_box(&mut b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 8192) as u128,
        hash_u32(&b, 14695981039346656037),
    )
}

fn lag_sum_2(a: &[u32], b: &mut [u32]) {
    let mut x = 33u32;
    let mut y = 22u32;
    for i in 0..b.len() {
        b[i] = x + y;
        y = x;
        x = a[i];
    }
}
fn time_lag_sum_2(rounds: usize) -> (u128, u64) {
    let a = small_u32(8192, 71);
    let mut b = vec![0u32; 8192];
    let start = Instant::now();
    for _ in 0..rounds {
        lag_sum_2(black_box(&a), black_box(&mut b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 8192) as u128,
        hash_u32(&b, 14695981039346656037),
    )
}

fn lag_sum_3(a: &[u32], b: &mut [u32]) {
    let mut x = 33u32;
    let mut y = 22u32;
    let mut z = 11u32;
    for i in 0..b.len() {
        b[i] = x + y + z;
        z = y;
        y = x;
        x = a[i];
    }
}
fn time_lag_sum_3(rounds: usize) -> (u128, u64) {
    let a = small_u32(8192, 71);
    let mut b = vec![0u32; 8192];
    let start = Instant::now();
    for _ in 0..rounds {
        lag_sum_3(black_box(&a), black_box(&mut b));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 8192) as u128,
        hash_u32(&b, 14695981039346656037),
    )
}

fn pixels(n: usize, mut state: u64) -> Vec<i32> {
    (0..n)
        .map(|_| {
            state = next(state);
            ((state >> 32) & 255) as i32
        })
        .collect()
}

fn box_mean(src: &[i32], dst: &mut [i32]) {
    for y in 4..60 {
        for x in 4..60 {
            let mut sum = 0;
            for row in y - 4..y + 4 {
                for column in x - 4..x + 4 {
                    sum += src[row * 64 + column];
                }
            }
            dst[y * 64 + x] = sum / 81;
        }
    }
}
fn time_box_mean(rounds: usize) -> (u128, u64) {
    let src = pixels(4096, 51);
    let mut dst = vec![0i32; 4096];

    let start = Instant::now();
    for _ in 0..rounds {
        box_mean(black_box(&src), black_box(&mut dst));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 3136) as u128,
        hash_i32(&dst, 14695981039346656037),
    )
}

fn gaussian_mean(src: &[i32], dst: &mut [i32]) {
    let mut weights = [0.0f32; 81];
    let mut norm = 0.0f32;
    for (i, w) in weights.iter_mut().enumerate() {
        let x = (i % 9) as i32 - 4;
        let y = (i / 9) as i32 - 4;
        *w = ((-f64::from(x * x + y * y) / 162.0).exp() / (162.0 * std::f64::consts::PI)) as f32;
        norm += *w;
    }
    for y in 4..60 {
        for x in 4..60 {
            let mut total = 0.0f32;
            for row in 0..9 {
                for column in 0..9 {
                    total +=
                        src[(y + row - 4) * 64 + x + column - 4] as f32 * weights[row * 9 + column];
                }
            }
            dst[y * 64 + x] = (total / norm) as i32;
        }
    }
}
fn time_gaussian_mean(rounds: usize) -> (u128, u64) {
    let src = pixels(4096, 51);
    let mut dst = vec![0i32; 4096];

    let start = Instant::now();
    for _ in 0..rounds {
        gaussian_mean(black_box(&src), black_box(&mut dst));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 3136) as u128,
        hash_i32(&dst, 14695981039346656037),
    )
}

fn dilate_square(src: &[i32], dst: &mut [i32], temp: &mut [i32]) {
    for y in 0..64 {
        for x in 0..64 {
            let i = y * 64 + x;
            let mut best = if x > 0 { src[i] } else { 0 };
            if x > 1 {
                best = best.max(src[i - 1]);
            }
            if x < 63 {
                best = best.max(src[i + 1]);
            }
            temp[i] = best;
        }
    }
    for y in 0..64 {
        for x in 0..64 {
            let i = y * 64 + x;
            let mut best = if y > 0 { temp[i] } else { 0 };
            if y > 1 {
                best = best.max(temp[i - 64]);
            }
            if y < 63 {
                best = best.max(temp[i + 64]);
            }
            dst[i] = best;
        }
    }
}
fn time_dilate_square(rounds: usize) -> (u128, u64) {
    let src = pixels(4096, 51);
    let mut dst = vec![0i32; 4096];
    let mut temp = vec![0i32; 4096];
    let start = Instant::now();
    for _ in 0..rounds {
        dilate_square(black_box(&src), black_box(&mut dst), black_box(&mut temp));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 4096) as u128,
        hash_i32(&dst, 14695981039346656037),
    )
}

fn diffuse_error(src: &[i32], dst: &mut [i32]) {
    dst.copy_from_slice(src);
    for y in 1..63 {
        for x in 1..63 {
            let i = y * 64 + x;
            let v = dst[i];
            dst[i] = if v > 127 { 255 } else { 0 };
            let error = v - dst[i];
            for (delta, weight) in [(1, 7), (63, 3), (64, 5), (65, 1)] {
                dst[i + delta] = (dst[i + delta] + error * weight / 16).clamp(0, 255);
            }
        }
    }
}
fn time_diffuse_error(rounds: usize) -> (u128, u64) {
    let src = pixels(4096, 51);
    let mut dst = vec![0i32; 4096];

    let start = Instant::now();
    for _ in 0..rounds {
        diffuse_error(black_box(&src), black_box(&mut dst));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 3844) as u128,
        hash_i32(&dst, 14695981039346656037),
    )
}

fn interpolate_linear(src: &[i32], dst: &mut [i32]) {
    for y in 0..256 {
        let v = (y % 4) as f32 * 0.25;
        for x in 0..256 {
            let u = (x % 4) as f32 * 0.25;
            let i = y / 4 * 64 + x / 4;
            let mut value = src[i] as f32 * (1.0 - u) * (1.0 - v);
            if x < 252 {
                value += src[i + 1] as f32 * u * (1.0 - v);
                if y < 252 {
                    value += src[i + 64] as f32 * (1.0 - u) * v + src[i + 65] as f32 * u * v;
                }
            }
            dst[y * 256 + x] = value as i32;
        }
    }
}
fn time_interpolate_linear(rounds: usize) -> (u128, u64) {
    let src = pixels(4096, 51);
    let mut dst = vec![0i32; 65536];

    let start = Instant::now();
    for _ in 0..rounds {
        interpolate_linear(black_box(&src), black_box(&mut dst));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 65536) as u128,
        hash_i32(&dst, 14695981039346656037),
    )
}

fn spline(a: f64, b: f64, c: f64, d: f64, t: f64) -> f64 {
    let left = (c - a) * 0.5;
    let right = (d - b) * 0.5;
    let bend = 3.0 * (c - b) - 2.0 * left - right;
    let twist = left + right - 2.0 * (c - b);
    b + t * (left + t * (bend + t * twist))
}

fn interpolate_cubic(src: &[i32], dst: &mut [i32]) {
    for y in 0..244 {
        for x in 0..244 {
            let mut lines = [0.0; 4];
            for (j, z) in lines.iter_mut().enumerate() {
                let i = (y / 4 + j) * 64 + x / 4;
                *z = spline(
                    src[i] as f64,
                    src[i + 1] as f64,
                    src[i + 2] as f64,
                    src[i + 3] as f64,
                    (x % 4) as f64 * 0.25,
                );
            }
            dst[y * 256 + x] = spline(
                lines[0],
                lines[1],
                lines[2],
                lines[3],
                (y % 4) as f64 * 0.25,
            ) as i32;
        }
    }
}
fn time_interpolate_cubic(rounds: usize) -> (u128, u64) {
    let src = pixels(4096, 51);
    let mut dst = vec![0i32; 65536];

    let start = Instant::now();
    for _ in 0..rounds {
        interpolate_cubic(black_box(&src), black_box(&mut dst));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 59536) as u128,
        hash_i32(&dst, 14695981039346656037),
    )
}

fn flux(src: &[i32], center: usize, neighbor: usize) -> f32 {
    let g = src[neighbor + 1] - src[neighbor - 1] + src[neighbor + 64] - src[neighbor - 64];
    let delta = (src[neighbor] - src[center]) as f64;
    (delta * (-f64::from(g * g)).exp()) as f32
}

fn anisotropic_step(src: &[i32], dst: &mut [i32]) {
    for y in 2..62 {
        for x in 2..62 {
            let i = y * 64 + x;
            let change = flux(src, i, i + 1)
                + flux(src, i, i - 1)
                + flux(src, i, i - 64)
                + flux(src, i, i + 64);
            dst[i] = (src[i] as f64 + change as f64 / 8.0) as i32;
        }
    }
}
fn time_anisotropic_step(rounds: usize) -> (u128, u64) {
    let src = pixels(4096, 51);
    let mut dst = vec![0i32; 4096];

    let start = Instant::now();
    for _ in 0..rounds {
        anisotropic_step(black_box(&src), black_box(&mut dst));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 3600) as u128,
        hash_i32(&dst, 14695981039346656037),
    )
}

fn bilateral_2(src: &[i32], dst: &mut [i32]) {
    for y in 1..63 {
        for x in 1..63 {
            let i = 64 * y + x;
            let mut total = 0.0;
            let mut mass = 0.0;
            for row in y - 1..y + 1 {
                for col in x - 1..x + 1 {
                    let j = 64 * row + col;
                    let dy = row as f64 - y as f64;
                    let dx = col as f64 - x as f64;
                    let diff = (src[i] - src[j]) as f64;
                    let distance = (dx * dx + dy * dy).sqrt() as f32 as f64;
                    let w = (-diff * diff / 288.0).exp() * (-distance * distance / 512.0).exp();
                    total += w * src[j] as f64;
                    mass += w;
                }
            }
            dst[i] = (total / mass) as i32;
        }
    }
}
fn time_bilateral_2(rounds: usize) -> (u128, u64) {
    let src = pixels(4096, 51);
    let mut dst = vec![0i32; 4096];

    let start = Instant::now();
    for _ in 0..rounds {
        bilateral_2(black_box(&src), black_box(&mut dst));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 3844) as u128,
        hash_i32(&dst, 14695981039346656037),
    )
}

fn bilateral_4(src: &[i32], dst: &mut [i32]) {
    for y in 2..62 {
        for x in 2..62 {
            let i = 64 * y + x;
            let mut total = 0.0;
            let mut mass = 0.0;
            for row in y - 2..y + 2 {
                for col in x - 2..x + 2 {
                    let j = 64 * row + col;
                    let dy = row as f64 - y as f64;
                    let dx = col as f64 - x as f64;
                    let diff = (src[i] - src[j]) as f64;
                    let distance = (dx * dx + dy * dy).sqrt() as f32 as f64;
                    let w = (-diff * diff / 288.0).exp() * (-distance * distance / 512.0).exp();
                    total += w * src[j] as f64;
                    mass += w;
                }
            }
            dst[i] = (total / mass) as i32;
        }
    }
}
fn time_bilateral_4(rounds: usize) -> (u128, u64) {
    let src = pixels(4096, 51);
    let mut dst = vec![0i32; 4096];

    let start = Instant::now();
    for _ in 0..rounds {
        bilateral_4(black_box(&src), black_box(&mut dst));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 3600) as u128,
        hash_i32(&dst, 14695981039346656037),
    )
}

fn ordered_2(src: &[i32], dst: &mut [i32]) {
    let mut threshold = vec![0i32; 4];
    for y in 0..2 {
        for x in 0..2 {
            let mut value = 0;
            for bit in 0..1 {
                value = 4 * value + (2 * (((x ^ y) >> bit) & 1) + ((x >> bit) & 1)) as i32;
            }
            threshold[y * 2 + x] = value;
        }
    }
    for i in 0..src.len() {
        let level = ((src[i] as f64 / 255.0).powf(2.0) * 255.0) as i32;
        dst[i] = level / 64;
    }
    for y in 0..64 {
        for x in 0..64 {
            let t = threshold[(y % 2) * 2 + x % 2];
            let i = y * 64 + x;
            dst[i] = if dst[i] > t { 255 } else { 0 };
        }
    }
}
fn time_ordered_2(rounds: usize) -> (u128, u64) {
    let src = pixels(4096, 51);
    let mut dst = vec![0i32; 4096];

    let start = Instant::now();
    for _ in 0..rounds {
        ordered_2(black_box(&src), black_box(&mut dst));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 4096) as u128,
        hash_i32(&dst, 14695981039346656037),
    )
}

fn ordered_3(src: &[i32], dst: &mut [i32]) {
    let mut threshold = vec![0i32; 9];
    for y in 0..3 {
        for x in 0..3 {
            let dx = x as i32;
            let dy = y as i32;
            let r = (dx - 1) * (dx - 1) + (dy - 1) * (dy - 1);
            let value = if r == 0 {
                0
            } else if r == 1 {
                1 + (dx + 2 * dy + 3) % 4
            } else {
                5 + dx + dy / 2
            };
            threshold[y * 3 + x] = value;
        }
    }
    for i in 0..src.len() {
        let level = ((src[i] as f64 / 255.0).powf(2.0) * 255.0) as i32;
        dst[i] = level / 28;
    }
    for y in 0..64 {
        for x in 0..64 {
            let t = threshold[(y % 3) * 3 + x % 3];
            let i = y * 64 + x;
            dst[i] = if dst[i] > t { 255 } else { 0 };
        }
    }
}
fn time_ordered_3(rounds: usize) -> (u128, u64) {
    let src = pixels(4096, 51);
    let mut dst = vec![0i32; 4096];

    let start = Instant::now();
    for _ in 0..rounds {
        ordered_3(black_box(&src), black_box(&mut dst));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 4096) as u128,
        hash_i32(&dst, 14695981039346656037),
    )
}

fn ordered_4(src: &[i32], dst: &mut [i32]) {
    let mut threshold = vec![0i32; 16];
    for y in 0..4 {
        for x in 0..4 {
            let mut value = 0;
            for bit in 0..2 {
                value = 4 * value + (2 * (((x ^ y) >> bit) & 1) + ((x >> bit) & 1)) as i32;
            }
            threshold[y * 4 + x] = value;
        }
    }
    for i in 0..src.len() {
        let level = ((src[i] as f64 / 255.0).powf(2.0) * 255.0) as i32;
        dst[i] = level / 16;
    }
    for y in 0..64 {
        for x in 0..64 {
            let t = threshold[(y % 4) * 4 + x % 4];
            let i = y * 64 + x;
            dst[i] = if dst[i] > t { 255 } else { 0 };
        }
    }
}
fn time_ordered_4(rounds: usize) -> (u128, u64) {
    let src = pixels(4096, 51);
    let mut dst = vec![0i32; 4096];

    let start = Instant::now();
    for _ in 0..rounds {
        ordered_4(black_box(&src), black_box(&mut dst));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 4096) as u128,
        hash_i32(&dst, 14695981039346656037),
    )
}

fn ordered_8(src: &[i32], dst: &mut [i32]) {
    let mut threshold = vec![0i32; 64];
    for y in 0..8 {
        for x in 0..8 {
            let mut value = 0;
            for bit in 0..3 {
                value = 4 * value + (2 * (((x ^ y) >> bit) & 1) + ((y >> bit) & 1)) as i32;
            }
            threshold[y * 8 + x] = value;
        }
    }
    for i in 0..src.len() {
        let level = ((src[i] as f64 / 255.0).powf(2.0) * 255.0) as i32;
        dst[i] = level / 4;
    }
    for y in 0..64 {
        for x in 0..64 {
            let t = threshold[(y % 8) * 8 + x % 8];
            let i = y * 64 + x;
            dst[i] = if dst[i] > t { 255 } else { 0 };
        }
    }
}
fn time_ordered_8(rounds: usize) -> (u128, u64) {
    let src = pixels(4096, 51);
    let mut dst = vec![0i32; 4096];

    let start = Instant::now();
    for _ in 0..rounds {
        ordered_8(black_box(&src), black_box(&mut dst));
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 4096) as u128,
        hash_i32(&dst, 14695981039346656037),
    )
}

fn corner_response(src: &[f32], moments: &mut [(f32, f32, f32)], out: &mut [f32]) {
    for row in 0..66 {
        for col in 0..66 {
            let i = (row + 1) * 68 + col + 1;
            let rising = src[i + 69] - src[i - 69];
            let falling = src[i - 67] - src[i + 67];
            let dx = (rising + falling + 2.0 * (src[i + 1] - src[i - 1])) / 12.0;
            let dy = (rising - falling + 2.0 * (src[i + 68] - src[i - 68])) / 12.0;
            moments[row * 66 + col] = (dx * dx, dx * dy, dy * dy);
        }
    }
    for row in 0..64 {
        for col in 0..64 {
            let (mut xx, mut xy, mut yy) = (0.0, 0.0, 0.0);
            for y in row..row + 3 {
                for x in col..col + 3 {
                    let (a, b, c) = moments[y * 66 + x];
                    xx += a;
                    xy += b;
                    yy += c;
                }
            }
            let trace = xx + yy;
            out[row * 64 + col] = xx * yy - xy * xy - 0.04 * trace * trace;
        }
    }
}
fn time_corner_response(rounds: usize) -> (u128, u64) {
    let src = samples_f32(4624, 17, 0);
    let mut moments = vec![(0.0, 0.0, 0.0); 4356];
    let mut out = vec![0.0; 4096];
    let start = Instant::now();
    for _ in 0..rounds {
        corner_response(
            black_box(&src),
            black_box(&mut moments),
            black_box(&mut out),
        );
    }
    let ns = start.elapsed().as_nanos();
    (
        ns * 1000 / (rounds * 4096) as u128,
        hash_f32(&out, 14695981039346656037),
    )
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    if args[1] == "list" {
        print!(concat!(
            "angle_atan2_f64\t117\n",
            "block2_cos_f32\t93\n",
            "block2_sin_f32\t55\n",
            "block4_abs_f32\t570\n",
            "block4_acos_f32\t37\n",
            "block4_acosh_f32\t17\n",
            "block4_asin_f32\t41\n",
            "block4_asinh_f32\t16\n",
            "block4_atan2_f32\t10\n",
            "block4_atan_f32\t45\n",
            "block4_atanh_f32\t17\n",
            "block4_ceil_f32\t650\n",
            "block4_cos_f32\t54\n",
            "block4_cosh_f32\t31\n",
            "block4_exp_f32\t84\n",
            "block4_exp_m1_f32\t31\n",
            "block4_floor_f32\t652\n",
            "block4_ln_1p_f32\t26\n",
            "block4_ln_f32\t33\n",
            "block4_logb_f32\t117\n",
            "block4_sin_f32\t63\n",
            "block4_sinh_f32\t36\n",
            "block4_sqrt_f32\t291\n",
            "block4_tan_f32\t16\n",
            "block4_tanh_f32\t15\n",
            "copy_two_i64\t1165\n",
            "fixed_abs_f32\t4189\n",
            "fixed_abs_f64\t4257\n",
            "fixed_acos_f32\t305\n",
            "fixed_acos_f64\t368\n",
            "fixed_acosh_f32\t85\n",
            "fixed_acosh_f64\t149\n",
            "fixed_asin_f32\t479\n",
            "fixed_asin_f64\t292\n",
            "fixed_asinh_f32\t139\n",
            "fixed_asinh_f64\t147\n",
            "fixed_atan2_f32\t122\n",
            "fixed_atan2_f64\t134\n",
            "fixed_atan_f32\t364\n",
            "fixed_atan_f64\t355\n",
            "fixed_atanh_f32\t163\n",
            "fixed_atanh_f64\t181\n",
            "fixed_cbrt_f32\t209\n",
            "fixed_cbrt_f64\t152\n",
            "fixed_ceil_f32\t5244\n",
            "fixed_ceil_f64\t9251\n",
            "fixed_copysign_f32\t3545\n",
            "fixed_copysign_f64\t3759\n",
            "fixed_cos_f32\t759\n",
            "fixed_cos_f64\t394\n",
            "fixed_cosh_f32\t83\n",
            "fixed_cosh_f64\t266\n",
            "fixed_exp10_f32\t132\n",
            "fixed_exp10_f64\t137\n",
            "fixed_exp2_f32\t825\n",
            "fixed_exp2_f64\t950\n",
            "fixed_exp_f32\t676\n",
            "fixed_exp_f64\t585\n",
            "fixed_exp_m1_f32\t251\n",
            "fixed_exp_m1_f64\t251\n",
            "fixed_fdim_f32\t1935\n",
            "fixed_fdim_f64\t1661\n",
            "fixed_floor_f32\t5051\n",
            "fixed_floor_f64\t9302\n",
            "fixed_fma_f32\t3405\n",
            "fixed_fma_f64\t5634\n",
            "fixed_fmod_f32\t485\n",
            "fixed_fmod_f64\t631\n",
            "fixed_hypot_f32\t115\n",
            "fixed_hypot_f64\t136\n",
            "fixed_ilogb_f32\t564\n",
            "fixed_ilogb_f64\t409\n",
            "fixed_ldexp_f32\t425\n",
            "fixed_ldexp_f64\t415\n",
            "fixed_ln_1p_f32\t270\n",
            "fixed_ln_1p_f64\t297\n",
            "fixed_ln_f32\t254\n",
            "fixed_ln_f64\t366\n",
            "fixed_log10_f32\t316\n",
            "fixed_log10_f64\t301\n",
            "fixed_log2_f32\t355\n",
            "fixed_log2_f64\t203\n",
            "fixed_max_f32\t2933\n",
            "fixed_max_f64\t2938\n",
            "fixed_min_f32\t2938\n",
            "fixed_min_f64\t3141\n",
            "fixed_modf_f32\t1273\n",
            "fixed_modf_f64\t1199\n",
            "fixed_nextafter_f32\t3319\n",
            "fixed_nextafter_f64\t4011\n",
            "fixed_powf_f32\t126\n",
            "fixed_powf_f64\t135\n",
            "fixed_round_even_f32\t5391\n",
            "fixed_round_even_f64\t9434\n",
            "fixed_round_f32\t5750\n",
            "fixed_round_f64\t5698\n",
            "fixed_sin_cos_f32\t490\n",
            "fixed_sin_cos_f64\t247\n",
            "fixed_sin_f32\t961\n",
            "fixed_sin_f64\t341\n",
            "fixed_sinh_f32\t293\n",
            "fixed_sinh_f64\t217\n",
            "fixed_sqrt_f32\t2355\n",
            "fixed_sqrt_f64\t1482\n",
            "fixed_tan_f32\t132\n",
            "fixed_tan_f64\t150\n",
            "fixed_tanh_f32\t110\n",
            "fixed_tanh_f64\t147\n",
            "fixed_trunc_f32\t5074\n",
            "fixed_trunc_f64\t9001\n",
            "index_acos_f32\t685\n",
            "index_acos_f64\t336\n",
            "index_acosh_f32\t128\n",
            "index_acosh_f64\t145\n",
            "index_asin_f32\t983\n",
            "index_asin_f64\t357\n",
            "index_asinh_f32\t139\n",
            "index_asinh_f64\t121\n",
            "index_atan2_f32\t89\n",
            "index_atan2_f64\t130\n",
            "index_atan_f32\t216\n",
            "index_atan_f64\t250\n",
            "index_atanh_f32\t766\n",
            "index_atanh_f64\t632\n",
            "index_cbrt_f32\t215\n",
            "index_cbrt_f64\t164\n",
            "index_cos_f32\t248\n",
            "index_cos_f64\t248\n",
            "index_cosh_f32\t385\n",
            "index_cosh_f64\t438\n",
            "index_exp10_f32\t163\n",
            "index_exp10_f64\t171\n",
            "index_exp2_f32\t713\n",
            "index_exp2_f64\t721\n",
            "index_exp_f32\t522\n",
            "index_exp_f64\t292\n",
            "index_exp_m1_f32\t227\n",
            "index_exp_m1_f64\t337\n",
            "index_ln_1p_f32\t254\n",
            "index_ln_1p_f64\t285\n",
            "index_ln_f32\t367\n",
            "index_ln_f64\t545\n",
            "index_log10_f32\t293\n",
            "index_log10_f64\t313\n",
            "index_log2_f32\t291\n",
            "index_log2_f64\t432\n",
            "index_round_f32\t3415\n",
            "index_round_f64\t3517\n",
            "index_sin_f32\t243\n",
            "index_sin_f64\t246\n",
            "index_sinh_f32\t339\n",
            "index_sinh_f64\t377\n",
            "index_sqrt_f32\t2317\n",
            "index_sqrt_f64\t1460\n",
            "index_tan_f32\t97\n",
            "index_tan_f64\t107\n",
            "index_tanh_f32\t981\n",
            "index_tanh_f64\t1284\n",
            "map_abs_f32\t504\n",
            "map_acos_f32\t36\n",
            "map_acos_f64\t43\n",
            "map_acosh_f32\t17\n",
            "map_acosh_f64\t19\n",
            "map_asin_f32\t58\n",
            "map_asin_f64\t45\n",
            "map_asinh_f32\t17\n",
            "map_asinh_f64\t18\n",
            "map_atan2_f32\t15\n",
            "map_atan2_f64\t14\n",
            "map_atan_f32\t44\n",
            "map_atan_f64\t44\n",
            "map_atanh_f32\t19\n",
            "map_atanh_f64\t23\n",
            "map_cbrt_f32\t27\n",
            "map_cbrt_f64\t19\n",
            "map_ceil_f32\t687\n",
            "map_cos_f32\t94\n",
            "map_cos_f64\t49\n",
            "map_cosh_f32\t36\n",
            "map_cosh_f64\t35\n",
            "map_exp10_f32\t16\n",
            "map_exp10_f64\t17\n",
            "map_exp2_f32\t102\n",
            "map_exp2_f64\t88\n",
            "map_exp_f32\t81\n",
            "map_exp_f64\t71\n",
            "map_exp_m1_f32\t31\n",
            "map_exp_m1_f64\t32\n",
            "map_floor_f32\t695\n",
            "map_hypot_f32\t14\n",
            "map_hypot_f64\t17\n",
            "map_ln_1p_f32\t34\n",
            "map_ln_1p_f64\t36\n",
            "map_ln_f32\t33\n",
            "map_ln_f64\t45\n",
            "map_log10_f32\t38\n",
            "map_log10_f64\t37\n",
            "map_log2_f32\t44\n",
            "map_log2_f64\t62\n",
            "map_logb_f32\t111\n",
            "map_nextafter_f32\t472\n",
            "map_nextafter_f64\t461\n",
            "map_powf_f32\t15\n",
            "map_powf_f64\t17\n",
            "map_remainder_f32\t207\n",
            "map_remainder_f64\t205\n",
            "map_sin_f32\t118\n",
            "map_sin_f64\t31\n",
            "map_sinh_f32\t29\n",
            "map_sinh_f64\t26\n",
            "map_sqrt_f32\t290\n",
            "map_tan_f32\t16\n",
            "map_tan_f64\t18\n",
            "map_tanh_f32\t15\n",
            "map_tanh_f64\t17\n",
            "pair_acos_f32\t14\n",
            "pair_acos_f64\t16\n",
            "pair_asin_f32\t25\n",
            "pair_asin_f64\t19\n",
            "pair_atan_f32\t17\n",
            "pair_atan_f64\t19\n",
            "pair_cbrt_f32\t11\n",
            "pair_cbrt_f64\t8\n",
            "pair_cos_f32\t34\n",
            "pair_cos_f64\t20\n",
            "pair_exp_f32\t33\n",
            "pair_exp_f64\t15\n",
            "pair_sin_f32\t41\n",
            "pair_sin_f64\t17\n",
            "pair_sinh_f32\t15\n",
            "pair_sinh_f64\t11\n",
            "power_powf_f32\t113\n",
            "power_powf_f64\t135\n",
            "anisotropic_step\t5\n",
            "bilateral_2\t4\n",
            "bilateral_4\t1\n",
            "box_mean\t6\n",
            "bytes_equal15_first\t2817\n",
            "bytes_equal15_last\t2813\n",
            "bytes_equal15_mid\t1699\n",
            "bytes_equal15_none\t2993\n",
            "bytes_equal16_first\t4942\n",
            "bytes_equal16_last\t4677\n",
            "bytes_equal16_mid\t4952\n",
            "bytes_equal16_none\t4668\n",
            "bytes_equal1_first\t288\n",
            "bytes_equal1_none\t266\n",
            "bytes_equal2_first\t611\n",
            "bytes_equal2_mid\t616\n",
            "bytes_equal2_none\t631\n",
            "bytes_equal31_first\t5764\n",
            "bytes_equal31_last\t4849\n",
            "bytes_equal31_mid\t4559\n",
            "bytes_equal31_none\t5431\n",
            "bytes_equal32_first\t6358\n",
            "bytes_equal32_last\t6916\n",
            "bytes_equal32_mid\t6325\n",
            "bytes_equal32_none\t6358\n",
            "bytes_equal3_first\t568\n",
            "bytes_equal3_last\t545\n",
            "bytes_equal3_mid\t563\n",
            "bytes_equal3_none\t604\n",
            "bytes_equal4_first\t1318\n",
            "bytes_equal4_last\t738\n",
            "bytes_equal4_mid\t649\n",
            "bytes_equal4_none\t682\n",
            "bytes_equal5_first\t534\n",
            "bytes_equal5_last\t536\n",
            "bytes_equal5_mid\t574\n",
            "bytes_equal5_none\t538\n",
            "bytes_equal63_first\t6898\n",
            "bytes_equal63_last\t4473\n",
            "bytes_equal63_mid\t7078\n",
            "bytes_equal63_none\t5842\n",
            "bytes_equal64_first\t6744\n",
            "bytes_equal64_last\t4731\n",
            "bytes_equal64_mid\t5086\n",
            "bytes_equal64_none\t5827\n",
            "bytes_equal6_first\t563\n",
            "bytes_equal6_last\t702\n",
            "bytes_equal6_mid\t632\n",
            "bytes_equal6_none\t717\n",
            "bytes_equal7_first\t729\n",
            "bytes_equal7_last\t819\n",
            "bytes_equal7_mid\t815\n",
            "bytes_equal7_none\t913\n",
            "bytes_equal8_first\t1237\n",
            "bytes_equal8_last\t1097\n",
            "bytes_equal8_mid\t1379\n",
            "bytes_equal8_none\t1297\n",
            "bytes_greater15_first\t1510\n",
            "bytes_greater15_last\t1648\n",
            "bytes_greater15_mid\t1653\n",
            "bytes_greater15_none\t2982\n",
            "bytes_greater16_first\t2645\n",
            "bytes_greater16_last\t2974\n",
            "bytes_greater16_mid\t2974\n",
            "bytes_greater16_none\t3003\n",
            "bytes_greater1_first\t353\n",
            "bytes_greater1_none\t333\n",
            "bytes_greater2_first\t385\n",
            "bytes_greater2_mid\t322\n",
            "bytes_greater2_none\t411\n",
            "bytes_greater31_first\t5267\n",
            "bytes_greater31_last\t5723\n",
            "bytes_greater31_mid\t5764\n",
            "bytes_greater31_none\t5644\n",
            "bytes_greater32_first\t5841\n",
            "bytes_greater32_last\t6510\n",
            "bytes_greater32_mid\t5827\n",
            "bytes_greater32_none\t5955\n",
            "bytes_greater3_first\t569\n",
            "bytes_greater3_last\t583\n",
            "bytes_greater3_mid\t475\n",
            "bytes_greater3_none\t620\n",
            "bytes_greater4_first\t776\n",
            "bytes_greater4_last\t775\n",
            "bytes_greater4_mid\t775\n",
            "bytes_greater4_none\t830\n",
            "bytes_greater5_first\t959\n",
            "bytes_greater5_last\t958\n",
            "bytes_greater5_mid\t156\n",
            "bytes_greater5_none\t1030\n",
            "bytes_greater63_first\t10175\n",
            "bytes_greater63_last\t9539\n",
            "bytes_greater63_mid\t11971\n",
            "bytes_greater63_none\t10008\n",
            "bytes_greater64_first\t12716\n",
            "bytes_greater64_last\t10661\n",
            "bytes_greater64_mid\t11909\n",
            "bytes_greater64_none\t11968\n",
            "bytes_greater6_first\t1143\n",
            "bytes_greater6_last\t1146\n",
            "bytes_greater6_mid\t1141\n",
            "bytes_greater6_none\t1164\n",
            "bytes_greater7_first\t1329\n",
            "bytes_greater7_last\t914\n",
            "bytes_greater7_mid\t777\n",
            "bytes_greater7_none\t826\n",
            "bytes_greater8_first\t589\n",
            "bytes_greater8_last\t1434\n",
            "bytes_greater8_mid\t1074\n",
            "bytes_greater8_none\t1631\n",
            "bytes_less15_first\t2479\n",
            "bytes_less15_last\t2487\n",
            "bytes_less15_mid\t2502\n",
            "bytes_less15_none\t2873\n",
            "bytes_less16_first\t1739\n",
            "bytes_less16_last\t1848\n",
            "bytes_less16_mid\t2062\n",
            "bytes_less16_none\t3154\n",
            "bytes_less1_first\t321\n",
            "bytes_less1_none\t355\n",
            "bytes_less2_first\t384\n",
            "bytes_less2_mid\t385\n",
            "bytes_less2_none\t417\n",
            "bytes_less31_first\t5750\n",
            "bytes_less31_last\t5764\n",
            "bytes_less31_mid\t5764\n",
            "bytes_less31_none\t6171\n",
            "bytes_less32_first\t6510\n",
            "bytes_less32_last\t5183\n",
            "bytes_less32_mid\t5217\n",
            "bytes_less32_none\t6510\n",
            "bytes_less3_first\t580\n",
            "bytes_less3_last\t568\n",
            "bytes_less3_mid\t545\n",
            "bytes_less3_none\t604\n",
            "bytes_less4_first\t753\n",
            "bytes_less4_last\t775\n",
            "bytes_less4_mid\t500\n",
            "bytes_less4_none\t517\n",
            "bytes_less5_first\t844\n",
            "bytes_less5_last\t806\n",
            "bytes_less5_mid\t759\n",
            "bytes_less5_none\t669\n",
            "bytes_less63_first\t7703\n",
            "bytes_less63_last\t7204\n",
            "bytes_less63_mid\t8363\n",
            "bytes_less63_none\t11684\n",
            "bytes_less64_first\t12585\n",
            "bytes_less64_last\t10948\n",
            "bytes_less64_mid\t11681\n",
            "bytes_less64_none\t12716\n",
            "bytes_less6_first\t1082\n",
            "bytes_less6_last\t1138\n",
            "bytes_less6_mid\t1092\n",
            "bytes_less6_none\t1212\n",
            "bytes_less7_first\t1257\n",
            "bytes_less7_last\t120\n",
            "bytes_less7_mid\t790\n",
            "bytes_less7_none\t869\n",
            "bytes_less8_first\t963\n",
            "bytes_less8_last\t982\n",
            "bytes_less8_mid\t1317\n",
            "bytes_less8_none\t1628\n",
            "column_sums_f32\t8109\n",
            "column_sums_f64\t8389\n",
            "compact_count_f32\t55\n",
            "compact_count_f64\t55\n",
            "compact_count_i32\t454\n",
            "compact_count_i64\t451\n",
            "compact_count_u16\t461\n",
            "compact_count_u8\t459\n",
            "compact_f32\t56\n",
            "compact_f64\t56\n",
            "compact_i32\t441\n",
            "compact_i64\t58\n",
            "compact_pair_f32\t43\n",
            "compact_pair_f64\t124\n",
            "compact_pair_i32\t46\n",
            "compact_pair_i64\t153\n",
            "compact_pair_u16\t45\n",
            "compact_pair_u8\t45\n",
            "compact_u16\t446\n",
            "compact_u8\t532\n",
            "convert_add_u16_to_u32\t852\n",
            "convert_add_u16_to_u64\t758\n",
            "convert_add_u16_to_u8\t741\n",
            "convert_add_u32_to_u16\t671\n",
            "convert_add_u32_to_u64\t831\n",
            "convert_add_u32_to_u8\t736\n",
            "convert_add_u64_to_u16\t797\n",
            "convert_add_u64_to_u32\t823\n",
            "convert_add_u64_to_u8\t797\n",
            "convert_add_u8_to_u16\t733\n",
            "convert_add_u8_to_u32\t847\n",
            "convert_add_u8_to_u64\t756\n",
            "convert_u16_to_u32\t826\n",
            "convert_u16_to_u64\t835\n",
            "convert_u16_to_u8\t863\n",
            "convert_u32_to_u16\t855\n",
            "convert_u32_to_u64\t835\n",
            "convert_u32_to_u8\t858\n",
            "convert_u64_to_u16\t852\n",
            "convert_u64_to_u32\t846\n",
            "convert_u64_to_u8\t783\n",
            "convert_u8_to_u16\t755\n",
            "convert_u8_to_u32\t822\n",
            "convert_u8_to_u64\t816\n",
            "corner_response\t53\n",
            "diffuse_error\t92\n",
            "dilate_square\t165\n",
            "divide_5_u64\t152080\n",
            "dot_i16_i16_to_i32\t456\n",
            "dot_i16_i16_to_i32_1024\t3626\n",
            "dot_i16_i16_to_i64\t538\n",
            "dot_i16_u16_to_i32_1024\t4215\n",
            "dot_i32_i32\t365\n",
            "dot_i64_i64\t642\n",
            "dot_i8_i8_to_i32\t457\n",
            "dot_i8_i8_to_i32_1024\t3801\n",
            "dot_i8_u8_to_i32\t530\n",
            "dot_i8_u8_to_i32_1024\t4170\n",
            "dot_mul_u16_u16_to_i32_1024\t3752\n",
            "dot_u8_i8_to_i32\t517\n",
            "dot_u8_u8_to_i32\t532\n",
            "dot_wrap_i16_u16_to_i32\t714\n",
            "dot_wrap_i8_i8_to_i64\t551\n",
            "dot_wrap_i8_i8_to_i64_1024\t4596\n",
            "dot_wrap_u16_u16_to_i32\t582\n",
            "dot_wrap_u16_u16_to_i64\t817\n",
            "dot_wrap_u8_u8_to_i16\t548\n",
            "dot_wrap_u8_u8_to_i32\t630\n",
            "dot_wrap_u8_u8_to_i64\t808\n",
            "dot_wrapmul_i16_i16\t548\n",
            "dot_wrapmul_i8_i8\t574\n",
            "dot_wrapmul_i8_i8_to_i32\t573\n",
            "dot_wrapmul_i8_i8_to_i32_1024\t4278\n",
            "dot_wrapmul_i8_u8_to_i32_1024\t5755\n",
            "dot_wrapmul_u16_u16_to_i32_1024\t6329\n",
            "dot_wrapmul_u8_i8_to_i32_1024\t5751\n",
            "dot_wrapmul_u8_u8_to_i32\t641\n",
            "dot_wrapmul_u8_u8_to_i32_1000\t5110\n",
            "dot_wrapmul_u8_u8_to_i32_1024\t5018\n",
            "double_filter_f32\t53\n",
            "double_filter_f64\t52\n",
            "double_filter_i32\t54\n",
            "double_filter_i64\t53\n",
            "double_filter_u16\t54\n",
            "double_filter_u8\t55\n",
            "expand_f32\t56\n",
            "expand_f64\t54\n",
            "expand_i32\t56\n",
            "expand_i64\t58\n",
            "expand_u16\t452\n",
            "expand_u8\t458\n",
            "find_zero_u16_first_10\t2795639\n",
            "find_zero_u16_first_16\t2754062\n",
            "find_zero_u16_first_256\t2835271\n",
            "find_zero_u16_first_28\t2801905\n",
            "find_zero_u16_first_51\t2822467\n",
            "find_zero_u16_first_999\t2815315\n",
            "find_zero_u16_middle_10\t863558\n",
            "find_zero_u16_middle_16\t609496\n",
            "find_zero_u16_middle_256\t38471\n",
            "find_zero_u16_middle_28\t420080\n",
            "find_zero_u16_middle_51\t253036\n",
            "find_zero_u16_middle_999\t13080\n",
            "find_zero_u16_none_10\t569801\n",
            "find_zero_u16_none_16\t392095\n",
            "find_zero_u16_none_256\t24928\n",
            "find_zero_u16_none_28\t160948\n",
            "find_zero_u16_none_51\t104687\n",
            "find_zero_u16_none_999\t6126\n",
            "find_zero_u32_first_10\t2876043\n",
            "find_zero_u32_first_16\t2915452\n",
            "find_zero_u32_first_256\t2919708\n",
            "find_zero_u32_first_28\t2847380\n",
            "find_zero_u32_first_51\t2917153\n",
            "find_zero_u32_first_999\t2843332\n",
            "find_zero_u32_middle_10\t876271\n",
            "find_zero_u32_middle_16\t641890\n",
            "find_zero_u32_middle_256\t49313\n",
            "find_zero_u32_middle_28\t300300\n",
            "find_zero_u32_middle_51\t252704\n",
            "find_zero_u32_middle_999\t13149\n",
            "find_zero_u32_none_10\t568505\n",
            "find_zero_u32_none_16\t369822\n",
            "find_zero_u32_none_256\t25955\n",
            "find_zero_u32_none_28\t170068\n",
            "find_zero_u32_none_51\t112495\n",
            "find_zero_u32_none_999\t4381\n",
            "find_zero_u64_first_10\t2919708\n",
            "find_zero_u64_first_16\t2842524\n",
            "find_zero_u64_first_256\t2919708\n",
            "find_zero_u64_first_28\t2840909\n",
            "find_zero_u64_first_51\t2844950\n",
            "find_zero_u64_first_999\t2842524\n",
            "find_zero_u64_middle_10\t761383\n",
            "find_zero_u64_middle_16\t607497\n",
            "find_zero_u64_middle_256\t49125\n",
            "find_zero_u64_middle_28\t298418\n",
            "find_zero_u64_middle_51\t237710\n",
            "find_zero_u64_middle_999\t11031\n",
            "find_zero_u64_none_10\t542005\n",
            "find_zero_u64_none_16\t352311\n",
            "find_zero_u64_none_256\t25938\n",
            "find_zero_u64_none_28\t150820\n",
            "find_zero_u64_none_51\t93773\n",
            "find_zero_u64_none_999\t6687\n",
            "find_zero_u8_first_10\t1678697\n",
            "find_zero_u8_first_16\t1937234\n",
            "find_zero_u8_first_256\t1999200\n",
            "find_zero_u8_first_28\t1965409\n",
            "find_zero_u8_first_51\t1961938\n",
            "find_zero_u8_first_999\t1951600\n",
            "find_zero_u8_middle_10\t719632\n",
            "find_zero_u8_middle_16\t499151\n",
            "find_zero_u8_middle_256\t36791\n",
            "find_zero_u8_middle_28\t356697\n",
            "find_zero_u8_middle_51\t168987\n",
            "find_zero_u8_middle_999\t11696\n",
            "find_zero_u8_none_10\t374672\n",
            "find_zero_u8_none_16\t239739\n",
            "find_zero_u8_none_256\t21195\n",
            "find_zero_u8_none_28\t121065\n",
            "find_zero_u8_none_51\t85326\n",
            "find_zero_u8_none_999\t5847\n",
            "first_mismatch_u16_first_10\t694637\n",
            "first_mismatch_u16_first_16\t926441\n",
            "first_mismatch_u16_first_256\t991867\n",
            "first_mismatch_u16_first_28\t983768\n",
            "first_mismatch_u16_first_51\t933445\n",
            "first_mismatch_u16_first_999\t990884\n",
            "first_mismatch_u16_middle_10\t580720\n",
            "first_mismatch_u16_middle_16\t435730\n",
            "first_mismatch_u16_middle_256\t31718\n",
            "first_mismatch_u16_middle_28\t273112\n",
            "first_mismatch_u16_middle_51\t166934\n",
            "first_mismatch_u16_middle_999\t9723\n",
            "first_mismatch_u16_none_10\t421408\n",
            "first_mismatch_u16_none_16\t242154\n",
            "first_mismatch_u16_none_256\t20613\n",
            "first_mismatch_u16_none_28\t107089\n",
            "first_mismatch_u16_none_51\t88125\n",
            "first_mismatch_u16_none_999\t4119\n",
            "first_mismatch_u32_first_10\t952018\n",
            "first_mismatch_u32_first_16\t921574\n",
            "first_mismatch_u32_first_256\t980681\n",
            "first_mismatch_u32_first_28\t926698\n",
            "first_mismatch_u32_first_51\t981162\n",
            "first_mismatch_u32_first_999\t980200\n",
            "first_mismatch_u32_middle_10\t635647\n",
            "first_mismatch_u32_middle_16\t468823\n",
            "first_mismatch_u32_middle_256\t30749\n",
            "first_mismatch_u32_middle_28\t244918\n",
            "first_mismatch_u32_middle_51\t138550\n",
            "first_mismatch_u32_middle_999\t8558\n",
            "first_mismatch_u32_none_10\t352609\n",
            "first_mismatch_u32_none_16\t210155\n",
            "first_mismatch_u32_none_256\t16229\n",
            "first_mismatch_u32_none_28\t116943\n",
            "first_mismatch_u32_none_51\t66310\n",
            "first_mismatch_u32_none_999\t4053\n",
            "first_mismatch_u64_first_10\t1176332\n",
            "first_mismatch_u64_first_16\t1292491\n",
            "first_mismatch_u64_first_256\t1202212\n",
            "first_mismatch_u64_first_28\t1303611\n",
            "first_mismatch_u64_first_51\t1299376\n",
            "first_mismatch_u64_first_999\t455063\n",
            "first_mismatch_u64_middle_10\t444089\n",
            "first_mismatch_u64_middle_16\t414748\n",
            "first_mismatch_u64_middle_256\t39713\n",
            "first_mismatch_u64_middle_28\t302069\n",
            "first_mismatch_u64_middle_51\t185625\n",
            "first_mismatch_u64_middle_999\t11608\n",
            "first_mismatch_u64_none_10\t392311\n",
            "first_mismatch_u64_none_16\t282422\n",
            "first_mismatch_u64_none_256\t22082\n",
            "first_mismatch_u64_none_28\t16789\n",
            "first_mismatch_u64_none_51\t80790\n",
            "first_mismatch_u64_none_999\t5431\n",
            "first_mismatch_u8_first_10\t1824152\n",
            "first_mismatch_u8_first_16\t986680\n",
            "first_mismatch_u8_first_256\t979144\n",
            "first_mismatch_u8_first_28\t963948\n",
            "first_mismatch_u8_first_51\t978091\n",
            "first_mismatch_u8_first_999\t921404\n",
            "first_mismatch_u8_middle_10\t623752\n",
            "first_mismatch_u8_middle_16\t466266\n",
            "first_mismatch_u8_middle_256\t32945\n",
            "first_mismatch_u8_middle_28\t310945\n",
            "first_mismatch_u8_middle_51\t181765\n",
            "first_mismatch_u8_middle_999\t10840\n",
            "first_mismatch_u8_none_10\t366703\n",
            "first_mismatch_u8_none_16\t245290\n",
            "first_mismatch_u8_none_256\t19453\n",
            "first_mismatch_u8_none_28\t116637\n",
            "first_mismatch_u8_none_51\t69928\n",
            "first_mismatch_u8_none_999\t4733\n",
            "first_unit_product_u16_first_10\t972763\n",
            "first_unit_product_u16_first_16\t950751\n",
            "first_unit_product_u16_first_256\t1186240\n",
            "first_unit_product_u16_first_28\t1182872\n",
            "first_unit_product_u16_first_51\t1146789\n",
            "first_unit_product_u16_first_999\t1186099\n",
            "first_unit_product_u16_middle_10\t433576\n",
            "first_unit_product_u16_middle_16\t320297\n",
            "first_unit_product_u16_middle_256\t23161\n",
            "first_unit_product_u16_middle_28\t167884\n",
            "first_unit_product_u16_middle_51\t116798\n",
            "first_unit_product_u16_middle_999\t6441\n",
            "first_unit_product_u16_none_10\t266454\n",
            "first_unit_product_u16_none_16\t168509\n",
            "first_unit_product_u16_none_256\t10752\n",
            "first_unit_product_u16_none_28\t88599\n",
            "first_unit_product_u16_none_51\t54330\n",
            "first_unit_product_u16_none_999\t3230\n",
            "first_unit_product_u32_first_10\t1193745\n",
            "first_unit_product_u32_first_16\t905879\n",
            "first_unit_product_u32_first_256\t969838\n",
            "first_unit_product_u32_first_28\t980873\n",
            "first_unit_product_u32_first_51\t896539\n",
            "first_unit_product_u32_first_999\t964320\n",
            "first_unit_product_u32_middle_10\t411015\n",
            "first_unit_product_u32_middle_16\t282510\n",
            "first_unit_product_u32_middle_256\t21800\n",
            "first_unit_product_u32_middle_28\t186585\n",
            "first_unit_product_u32_middle_51\t118526\n",
            "first_unit_product_u32_middle_999\t6146\n",
            "first_unit_product_u32_none_10\t266028\n",
            "first_unit_product_u32_none_16\t163143\n",
            "first_unit_product_u32_none_256\t10526\n",
            "first_unit_product_u32_none_28\t86350\n",
            "first_unit_product_u32_none_51\t47871\n",
            "first_unit_product_u32_none_999\t2350\n",
            "first_unit_product_u64_first_10\t964878\n",
            "first_unit_product_u64_first_16\t979144\n",
            "first_unit_product_u64_first_256\t957946\n",
            "first_unit_product_u64_first_28\t970591\n",
            "first_unit_product_u64_first_51\t963577\n",
            "first_unit_product_u64_first_999\t960154\n",
            "first_unit_product_u64_middle_10\t408998\n",
            "first_unit_product_u64_middle_16\t287927\n",
            "first_unit_product_u64_middle_256\t18724\n",
            "first_unit_product_u64_middle_28\t187688\n",
            "first_unit_product_u64_middle_51\t110904\n",
            "first_unit_product_u64_middle_999\t6133\n",
            "first_unit_product_u64_none_10\t260688\n",
            "first_unit_product_u64_none_16\t165782\n",
            "first_unit_product_u64_none_256\t11469\n",
            "first_unit_product_u64_none_28\t85196\n",
            "first_unit_product_u64_none_51\t52596\n",
            "first_unit_product_u64_none_999\t3047\n",
            "first_unit_product_u8_first_10\t879662\n",
            "first_unit_product_u8_first_16\t979048\n",
            "first_unit_product_u8_first_256\t958681\n",
            "first_unit_product_u8_first_28\t979624\n",
            "first_unit_product_u8_first_51\t909174\n",
            "first_unit_product_u8_first_999\t980584\n",
            "first_unit_product_u8_middle_10\t394758\n",
            "first_unit_product_u8_middle_16\t306007\n",
            "first_unit_product_u8_middle_256\t22048\n",
            "first_unit_product_u8_middle_28\t187371\n",
            "first_unit_product_u8_middle_51\t108312\n",
            "first_unit_product_u8_middle_999\t6050\n",
            "first_unit_product_u8_none_10\t243191\n",
            "first_unit_product_u8_none_16\t157272\n",
            "first_unit_product_u8_none_256\t11418\n",
            "first_unit_product_u8_none_28\t84671\n",
            "first_unit_product_u8_none_51\t50406\n",
            "first_unit_product_u8_none_999\t2984\n",
            "gaussian_mean\t6\n",
            "increment_3_u16\t1286505\n",
            "increment_3_u32\t1556178\n",
            "increment_3_u64\t1556905\n",
            "increment_3_u8\t1240541\n",
            "increment_5_u16\t1064396\n",
            "increment_5_u32\t999001\n",
            "increment_5_u64\t999500\n",
            "increment_5_u8\t1057082\n",
            "interleave_add_1_8\t38527\n",
            "interleave_add_33_64\t2164\n",
            "interleave_add_65_128\t632\n",
            "interleave_add_9_32\t5455\n",
            "interleave_mixed_add_1_8\t20512\n",
            "interleave_mixed_add_33_64\t603\n",
            "interleave_mixed_add_65_128\t155\n",
            "interleave_mixed_add_9_32\t1807\n",
            "interleave_mixed_total_1_8\t26019\n",
            "interleave_mixed_total_33_64\t791\n",
            "interleave_mixed_total_65_128\t203\n",
            "interleave_mixed_total_9_32\t2380\n",
            "interleave_total_1_8\t56805\n",
            "interleave_total_33_64\t3107\n",
            "interleave_total_65_128\t830\n",
            "interleave_total_9_32\t7285\n",
            "interpolate_cubic\t1\n",
            "interpolate_linear\t2\n",
            "lag_sum_1\t759\n",
            "lag_sum_2\t696\n",
            "lag_sum_3\t486\n",
            "lanes16_abs_f32\t632\n",
            "lanes16_add_f32_f32\t359\n",
            "lanes16_ceil_f32\t621\n",
            "lanes16_count_ones_u16\t838\n",
            "lanes16_count_ones_u8\t801\n",
            "lanes16_div_f32_f32\t311\n",
            "lanes16_floor_f32\t621\n",
            "lanes16_leading_zeros_u16\t378\n",
            "lanes16_leading_zeros_u8\t618\n",
            "lanes16_mul_f32_f32\t284\n",
            "lanes16_reverse_bits_u16\t146\n",
            "lanes16_reverse_bits_u8\t197\n",
            "lanes16_round_even_f32\t397\n",
            "lanes16_sitofp_i16_to_f32\t361\n",
            "lanes16_sitofp_i32_to_f32\t477\n",
            "lanes16_sitofp_i8_to_f32\t484\n",
            "lanes16_sqrt_f32\t290\n",
            "lanes16_sub_f32_f32\t381\n",
            "lanes16_swap_bytes_u16\t584\n",
            "lanes16_trailing_zeros_u16\t585\n",
            "lanes16_trailing_zeros_u8\t593\n",
            "lanes16_trunc_f32\t620\n",
            "lanes16_uitofp_u16_to_f32\t480\n",
            "lanes16_uitofp_u32_to_f32\t410\n",
            "lanes16_uitofp_u8_to_f32\t466\n",
            "lanes2_abs_f64\t453\n",
            "lanes2_add_f64_f64\t619\n",
            "lanes2_ceil_f64\t548\n",
            "lanes2_count_ones_u64\t755\n",
            "lanes2_div_f64_f64\t306\n",
            "lanes2_floor_f64\t396\n",
            "lanes2_leading_zeros_u64\t325\n",
            "lanes2_mul_f64_f64\t396\n",
            "lanes2_reverse_bits_u64\t125\n",
            "lanes2_round_even_f64\t379\n",
            "lanes2_sitofp_i16_to_f64\t467\n",
            "lanes2_sitofp_i32_to_f64\t481\n",
            "lanes2_sitofp_i64_to_f32\t438\n",
            "lanes2_sitofp_i64_to_f64\t407\n",
            "lanes2_sitofp_i8_to_f64\t494\n",
            "lanes2_sqrt_f64\t178\n",
            "lanes2_sub_f64_f64\t665\n",
            "lanes2_swap_bytes_u64\t748\n",
            "lanes2_trailing_zeros_u64\t674\n",
            "lanes2_trunc_f64\t553\n",
            "lanes2_uitofp_divide_u64_to_f32\t100\n",
            "lanes2_uitofp_u16_to_f64\t692\n",
            "lanes2_uitofp_u32_to_f64\t734\n",
            "lanes2_uitofp_u64_to_f32\t111\n",
            "lanes2_uitofp_u64_to_f64\t109\n",
            "lanes2_uitofp_u8_to_f64\t723\n",
            "lanes32_count_ones_u8\t652\n",
            "lanes32_leading_zeros_u8\t521\n",
            "lanes32_reverse_bits_u8\t197\n",
            "lanes32_trailing_zeros_u8\t566\n",
            "lanes4_abs_f64\t602\n",
            "lanes4_add_f32_f32\t409\n",
            "lanes4_add_f64_f64\t464\n",
            "lanes4_ceil_f64\t415\n",
            "lanes4_count_ones_u32\t741\n",
            "lanes4_count_ones_u64\t734\n",
            "lanes4_div_f32_f32\t314\n",
            "lanes4_div_f64_f64\t321\n",
            "lanes4_divide_i32_i32\t28\n",
            "lanes4_divide_u32_u32\t40\n",
            "lanes4_floor_f64\t381\n",
            "lanes4_fptosi_f32_to_i32\t121\n",
            "lanes4_fptosi_f64_to_i32\t132\n",
            "lanes4_leading_zeros_u32\t782\n",
            "lanes4_leading_zeros_u64\t342\n",
            "lanes4_mul_f32_f32\t476\n",
            "lanes4_mul_f64_f64\t685\n",
            "lanes4_reverse_bits_u32\t156\n",
            "lanes4_reverse_bits_u64\t158\n",
            "lanes4_round_even_f32\t680\n",
            "lanes4_round_even_f64\t565\n",
            "lanes4_sitofp_i16_to_f32\t667\n",
            "lanes4_sitofp_i16_to_f64\t671\n",
            "lanes4_sitofp_i32_to_f32\t634\n",
            "lanes4_sitofp_i32_to_f64\t497\n",
            "lanes4_sitofp_i64_to_f32\t505\n",
            "lanes4_sitofp_i64_to_f64\t492\n",
            "lanes4_sitofp_i8_to_f32\t519\n",
            "lanes4_sitofp_i8_to_f64\t491\n",
            "lanes4_sitofp_with_const_i32_to_f64\t700\n",
            "lanes4_sitofp_with_zeroinitializer_i32_to_f64\t749\n",
            "lanes4_sqrt_f64\t180\n",
            "lanes4_sub_f32_f32\t476\n",
            "lanes4_sub_f64_f64\t710\n",
            "lanes4_swap_bytes_u32\t341\n",
            "lanes4_swap_bytes_u64\t750\n",
            "lanes4_trailing_zeros_u32\t640\n",
            "lanes4_trailing_zeros_u64\t473\n",
            "lanes4_trunc_f32\t647\n",
            "lanes4_trunc_f64\t587\n",
            "lanes4_uitofp_u16_to_f32\t836\n",
            "lanes4_uitofp_u16_to_f64\t824\n",
            "lanes4_uitofp_u32_to_f32\t702\n",
            "lanes4_uitofp_u32_to_f64\t799\n",
            "lanes4_uitofp_u64_to_f32\t17\n",
            "lanes4_uitofp_u64_to_f64\t115\n",
            "lanes4_uitofp_u8_to_f32\t836\n",
            "lanes4_uitofp_u8_to_f64\t823\n",
            "lanes8_abs_f32\t612\n",
            "lanes8_abs_f64\t606\n",
            "lanes8_add_f32_f32\t505\n",
            "lanes8_add_f64_f64\t636\n",
            "lanes8_ceil_f32\t496\n",
            "lanes8_ceil_f64\t471\n",
            "lanes8_count_ones_u16\t834\n",
            "lanes8_count_ones_u32\t834\n",
            "lanes8_div_f32_f32\t309\n",
            "lanes8_div_f64_f64\t319\n",
            "lanes8_floor_f32\t387\n",
            "lanes8_floor_f64\t376\n",
            "lanes8_fptosi_f32_to_i16\t100\n",
            "lanes8_fptosi_f32_to_i32\t94\n",
            "lanes8_fptosi_f32_to_i64\t94\n",
            "lanes8_fptosi_f32_to_i8\t99\n",
            "lanes8_fptosi_f64_to_i16\t60\n",
            "lanes8_fptosi_f64_to_i32\t111\n",
            "lanes8_fptosi_f64_to_i64\t102\n",
            "lanes8_fptosi_f64_to_i8\t100\n",
            "lanes8_fptoui_f32_to_u16\t100\n",
            "lanes8_fptoui_f32_to_u32\t94\n",
            "lanes8_fptoui_f32_to_u64\t100\n",
            "lanes8_fptoui_f32_to_u8\t95\n",
            "lanes8_fptoui_f64_to_u16\t105\n",
            "lanes8_fptoui_f64_to_u32\t105\n",
            "lanes8_fptoui_f64_to_u64\t104\n",
            "lanes8_fptoui_f64_to_u8\t105\n",
            "lanes8_leading_zeros_u16\t563\n",
            "lanes8_leading_zeros_u32\t782\n",
            "lanes8_mul_f32_f32\t416\n",
            "lanes8_mul_f64_f64\t459\n",
            "lanes8_reverse_bits_u16\t153\n",
            "lanes8_reverse_bits_u32\t161\n",
            "lanes8_round_even_f32\t324\n",
            "lanes8_round_even_f64\t378\n",
            "lanes8_sitofp_i16_to_f32\t336\n",
            "lanes8_sitofp_i16_to_f64\t318\n",
            "lanes8_sitofp_i32_to_f32\t440\n",
            "lanes8_sitofp_i32_to_f64\t530\n",
            "lanes8_sitofp_i64_to_f32\t280\n",
            "lanes8_sitofp_i64_to_f64\t531\n",
            "lanes8_sitofp_i8_to_f32\t509\n",
            "lanes8_sitofp_i8_to_f64\t501\n",
            "lanes8_sqrt_f32\t290\n",
            "lanes8_sqrt_f64\t180\n",
            "lanes8_sub_f32_f32\t437\n",
            "lanes8_sub_f64_f64\t477\n",
            "lanes8_swap_bytes_u16\t443\n",
            "lanes8_swap_bytes_u32\t439\n",
            "lanes8_trailing_zeros_u16\t595\n",
            "lanes8_trailing_zeros_u32\t557\n",
            "lanes8_trunc_f32\t316\n",
            "lanes8_trunc_f64\t378\n",
            "lanes8_uitofp_u16_to_f32\t359\n",
            "lanes8_uitofp_u16_to_f64\t331\n",
            "lanes8_uitofp_u32_to_f32\t487\n",
            "lanes8_uitofp_u32_to_f64\t338\n",
            "lanes8_uitofp_u64_to_f32\t102\n",
            "lanes8_uitofp_u64_to_f64\t114\n",
            "lanes8_uitofp_u8_to_f32\t531\n",
            "lanes8_uitofp_u8_to_f64\t407\n",
            "last_between_i32\t45\n",
            "last_between_i64\t42\n",
            "last_between_u8\t50\n",
            "last_high_i32\t654\n",
            "last_high_i64\t732\n",
            "last_high_u8\t774\n",
            "last_matching_i32\t33\n",
            "last_matching_i64\t47\n",
            "last_matching_u8\t57\n",
            "last_quotient_i32\t49\n",
            "last_quotient_i64\t47\n",
            "last_quotient_u8\t54\n",
            "last_three_i32\t53\n",
            "last_three_i64\t55\n",
            "last_three_scaled_i32\t21\n",
            "last_three_scaled_i64\t20\n",
            "last_three_scaled_u8\t43\n",
            "last_three_u8\t55\n",
            "last_with_mix_i32\t52\n",
            "last_with_mix_i64\t57\n",
            "last_with_mix_u8\t433\n",
            "max_from_0_f32_1024\t2944\n",
            "max_from_0_f32_30\t95265\n",
            "max_from_1000_u32_256\t22385\n",
            "max_from_100_i32_1024\t3701\n",
            "max_from_100_u32_1024\t5775\n",
            "max_from_neg10000000_f32\t367\n",
            "max_from_neg1000_f32\t367\n",
            "max_from_seed_f32\t358\n",
            "max_from_seed_i32\t469\n",
            "max_from_seed_i32_1024\t2877\n",
            "max_from_seed_u32\t730\n",
            "max_from_seed_u32_1024\t5785\n",
            "min_from_0_f32_1024\t2862\n",
            "min_from_1000_i32_256\t14702\n",
            "min_from_100_i32_1024\t3836\n",
            "min_from_100_u32_1024\t5789\n",
            "min_from_990_f32\t358\n",
            "min_from_neg10000000_f32\t392\n",
            "min_from_seed_f32\t352\n",
            "min_from_seed_i32\t481\n",
            "min_from_seed_i32_1024\t3342\n",
            "min_from_seed_u32\t729\n",
            "min_from_seed_u32_1024\t5789\n",
            "minimum_3_i16\t933445\n",
            "minimum_3_i8\t873057\n",
            "minimum_5_i16\t755002\n",
            "minimum_5_i8\t754717\n",
            "mixed_splats\t202\n",
            "ordered_2\t26\n",
            "ordered_3\t5\n",
            "ordered_4\t5\n",
            "ordered_8\t5\n",
            "remainder_5_i32\t166085\n",
            "row_increment_sum\t281\n",
            "scaled_add_disjoint_2\t954381\n",
            "scaled_add_disjoint_3\t843028\n",
            "scaled_add_disjoint_4\t665247\n",
            "self_scaled_add_disjoint_2\t717257\n",
            "self_scaled_add_disjoint_3\t786535\n",
            "self_scaled_add_disjoint_4\t564079\n",
            "slide_backward_1000\t2\n",
            "slide_backward_32\t63\n",
            "slide_forward_1000\t2\n",
            "slide_forward_32\t63\n",
            "slide_in_place_1000\t2\n",
            "slide_in_place_32\t63\n",
            "slide_lag_1000\t2\n",
            "slide_lag_32\t63\n",
            "slide_lead_1000\t2\n",
            "slide_lead_32\t63\n",
            "splat_square\t713\n",
            "split_filter_f32\t46\n",
            "split_filter_f64\t46\n",
            "split_filter_i32\t47\n",
            "split_filter_i64\t178\n",
            "split_filter_u16\t46\n",
            "split_filter_u8\t50\n",
            "spread_0001\t1364\n",
            "spread_0010\t1365\n",
            "spread_0011\t1367\n",
            "spread_0100\t1364\n",
            "spread_0101\t1364\n",
            "spread_0110\t1358\n",
            "spread_0111\t1236\n",
            "spread_1000\t1361\n",
            "spread_1001\t1364\n",
            "spread_1010\t1365\n",
            "spread_1011\t1121\n",
            "spread_1100\t1239\n",
            "spread_1101\t1121\n",
            "spread_1110\t1087\n",
            "start_loaded_f32_1000\t414\n",
            "start_loaded_f32_12\t31590\n",
            "start_loaded_f32_16\t24310\n",
            "start_loaded_f32_20\t19624\n",
            "start_loaded_f32_200\t2019\n",
            "start_loaded_f32_24\t16527\n",
            "start_loaded_f32_28\t11511\n",
            "start_loaded_f32_32\t12319\n",
            "start_loaded_f32_36\t21662\n",
            "start_loaded_f32_4\t80888\n",
            "start_loaded_f32_40\t10028\n",
            "start_loaded_f32_44\t9205\n",
            "start_loaded_f32_48\t6804\n",
            "start_loaded_f32_52\t7827\n",
            "start_loaded_f32_56\t7273\n",
            "start_loaded_f32_60\t6698\n",
            "start_loaded_f32_64\t6195\n",
            "start_loaded_f32_8\t45461\n",
            "start_loaded_u32_1000\t60976\n",
            "start_loaded_u32_12\t399297\n",
            "start_loaded_u32_16\t307125\n",
            "start_loaded_u32_20\t254712\n",
            "start_loaded_u32_200\t189394\n",
            "start_loaded_u32_24\t203451\n",
            "start_loaded_u32_28\t21275\n",
            "start_loaded_u32_32\t168282\n",
            "start_loaded_u32_36\t312813\n",
            "start_loaded_u32_4\t648845\n",
            "start_loaded_u32_40\t280269\n",
            "start_loaded_u32_44\t255938\n",
            "start_loaded_u32_48\t235938\n",
            "start_loaded_u32_52\t219780\n",
            "start_loaded_u32_56\t202233\n",
            "start_loaded_u32_60\t128899\n",
            "start_loaded_u32_64\t159114\n",
            "start_loaded_u32_8\t524549\n",
            "start_rows_f32_1000\t480\n",
            "start_rows_f32_12\t37189\n",
            "start_rows_f32_16\t28680\n",
            "start_rows_f32_20\t23330\n",
            "start_rows_f32_200\t300\n",
            "start_rows_f32_24\t19647\n",
            "start_rows_f32_28\t16981\n",
            "start_rows_f32_32\t14949\n",
            "start_rows_f32_36\t13344\n",
            "start_rows_f32_4\t92840\n",
            "start_rows_f32_40\t12056\n",
            "start_rows_f32_44\t10994\n",
            "start_rows_f32_48\t10105\n",
            "start_rows_f32_52\t9353\n",
            "start_rows_f32_56\t8699\n",
            "start_rows_f32_60\t8132\n",
            "start_rows_f32_64\t7376\n",
            "start_rows_f32_8\t53038\n",
            "start_rows_u32_1000\t4753\n",
            "start_rows_u32_12\t45527\n",
            "start_rows_u32_16\t44643\n",
            "start_rows_u32_20\t3140\n",
            "start_rows_u32_200\t23234\n",
            "start_rows_u32_24\t31623\n",
            "start_rows_u32_28\t18133\n",
            "start_rows_u32_32\t21570\n",
            "start_rows_u32_36\t38198\n",
            "start_rows_u32_4\t119640\n",
            "start_rows_u32_40\t37879\n",
            "start_rows_u32_44\t31014\n",
            "start_rows_u32_48\t36019\n",
            "start_rows_u32_52\t27473\n",
            "start_rows_u32_56\t23873\n",
            "start_rows_u32_60\t16534\n",
            "start_rows_u32_64\t17408\n",
            "start_rows_u32_8\t60189\n",
            "start_zero_f32_1000\t3799\n",
            "start_zero_f32_12\t35964\n",
            "start_zero_f32_16\t27657\n",
            "start_zero_f32_20\t128271\n",
            "start_zero_f32_200\t18961\n",
            "start_zero_f32_24\t19229\n",
            "start_zero_f32_28\t103370\n",
            "start_zero_f32_32\t92265\n",
            "start_zero_f32_36\t84482\n",
            "start_zero_f32_4\t88358\n",
            "start_zero_f32_40\t78394\n",
            "start_zero_f32_44\t73125\n",
            "start_zero_f32_48\t68150\n",
            "start_zero_f32_52\t63784\n",
            "start_zero_f32_56\t59964\n",
            "start_zero_f32_60\t56574\n",
            "start_zero_f32_64\t52609\n",
            "start_zero_f32_8\t50201\n",
            "start_zero_u32_1000\t59524\n",
            "start_zero_u32_12\t392526\n",
            "start_zero_u32_16\t199872\n",
            "start_zero_u32_20\t173792\n",
            "start_zero_u32_200\t192308\n",
            "start_zero_u32_24\t155705\n",
            "start_zero_u32_28\t141052\n",
            "start_zero_u32_32\t115741\n",
            "start_zero_u32_36\t306260\n",
            "start_zero_u32_4\t592557\n",
            "start_zero_u32_40\t279955\n",
            "start_zero_u32_44\t260335\n",
            "start_zero_u32_48\t239189\n",
            "start_zero_u32_52\t217543\n",
            "start_zero_u32_56\t196232\n",
            "start_zero_u32_60\t100766\n",
            "start_zero_u32_64\t93731\n",
            "start_zero_u32_8\t479478\n",
            "stream_add_1_i32_4\t815129\n",
            "stream_add_1_i32_5\t805153\n",
            "stream_add_1_i64_5\t835422\n",
            "stream_add_2_i16\t595\n",
            "stream_add_2_i8\t552\n",
            "stream_add_42_i32\t637\n",
            "stream_add_42_i64_1000\t6410\n",
            "stream_add_i32\t446\n",
            "stream_add_i32_128\t34492\n",
            "stream_add_i32_200\t22978\n",
            "stream_add_i32_256\t16787\n",
            "stream_add_i32_430\t10609\n",
            "stream_add_i32_431\t9823\n",
            "stream_add_i32_8\t389772\n",
            "stream_add_i64_128\t39279\n",
            "stream_add_i64_431\t14130\n",
            "stream_add_i8_1024\t4124\n",
            "stream_and_1_i8_100\t52493\n",
            "stream_broadcast_i32\t4589\n",
            "stream_broadcast_i32_1024\t32337\n",
            "stream_broadcast_i64_1024\t19649\n",
            "stream_broadcast_i64_1025\t22223\n",
            "stream_broadcast_i8\t1458\n",
            "stream_copy_f32_400\t66845\n",
            "stream_copy_i32\t3989\n",
            "stream_copy_i32_20\t347464\n",
            "stream_copy_i64\t2035\n",
            "stream_copy_i8\t14532\n",
            "stream_copy_i8_1024\t33104\n",
            "stream_copy_i8_17\t375389\n",
            "stream_copy_i8_18\t363108\n",
            "stream_copy_i8_19\t224442\n",
            "stream_copy_i8_20\t325309\n",
            "stream_copy_i8_34\t221976\n",
            "stream_fadd_1_f64\t857\n",
            "stream_fadd_3_f32_100\t202429\n",
            "stream_fadd_f32\t2384\n",
            "stream_fadd_f32_16\t307125\n",
            "stream_fadd_f32_400\t61275\n",
            "stream_fadd_f32_431\t38605\n",
            "stream_fadd_f64\t948\n",
            "stream_fadd_f64_431\t24868\n",
            "stream_fdiv_3_f32_100\t88810\n",
            "stream_fill_0_i32\t4283\n",
            "stream_fill_0_i32_1030\t31832\n",
            "stream_fill_0_i32_15\t591541\n",
            "stream_fill_0_i64_3\t1309758\n",
            "stream_fill_0_i8\t1340\n",
            "stream_fill_0_i8_100\t75245\n",
            "stream_fill_1_i16_15\t416667\n",
            "stream_fill_1_i16_255\t74839\n",
            "stream_fill_1_i16_257\t237259\n",
            "stream_fill_1_i16_65535\t445\n",
            "stream_fill_1_i16_65537\t778\n",
            "stream_fill_1_i32_1024\t31810\n",
            "stream_fill_1_i32_16\t601540\n",
            "stream_fill_1_i32_17\t523341\n",
            "stream_fill_1_i32_7\t1022599\n",
            "stream_fill_1_i64\t2008\n",
            "stream_fill_1_i64_1024\t15355\n",
            "stream_fill_1_i8\t1453\n",
            "stream_fill_1_i8_1024\t11342\n",
            "stream_fill_1_i8_1039\t10005\n",
            "stream_fill_1_i8_64\t86041\n",
            "stream_fill_42_i32\t4268\n",
            "stream_fmul_3_f32\t3196\n",
            "stream_fmul_3_f32_100\t200401\n",
            "stream_fmul_3_f64\t913\n",
            "stream_fmul_3_f64_9\t330589\n",
            "stream_fmul_f32\t2408\n",
            "stream_fmul_f32_16\t306072\n",
            "stream_fmul_f32_400\t61425\n",
            "stream_fmul_scalar_f32_256\t97901\n",
            "stream_fpext_f32_to_f64\t482\n",
            "stream_fptrunc_f64_to_f32\t481\n",
            "stream_fsub_3_f32_100\t200401\n",
            "stream_fsub_f32_16\t292877\n",
            "stream_fsub_f32_400\t54945\n",
            "stream_iota_i16\t1453\n",
            "stream_iota_i32\t1340\n",
            "stream_iota_i32_1024\t10501\n",
            "stream_iota_i32_17\t393732\n",
            "stream_iota_i64\t1328\n",
            "stream_iota_i64_19\t341099\n",
            "stream_iota_i8\t1343\n",
            "stream_iota_i8_10015\t973\n",
            "stream_iota_i8_7\t1003915\n",
            "stream_max_f32\t119\n",
            "stream_max_f32_4096\t348\n",
            "stream_max_f64_4096\t381\n",
            "stream_max_i32\t522\n",
            "stream_max_u32\t651\n",
            "stream_min_f32\t125\n",
            "stream_min_f32_4096\t337\n",
            "stream_min_f64_4096\t383\n",
            "stream_min_i32\t516\n",
            "stream_min_u32\t617\n",
            "stream_mul_3_i32\t609\n",
            "stream_mul_i32\t521\n",
            "stream_negate_f32\t2312\n",
            "stream_negate_f32_100\t147059\n",
            "stream_or_1_i8_100\t50378\n",
            "stream_sdiv_3_i64_1024\t2845\n",
            "stream_sdiv_3_i64_1025\t2850\n",
            "stream_sdiv_3_i8_100\t36819\n",
            "stream_sdiv_i64_1024\t807\n",
            "stream_sdiv_i64_1025\t807\n",
            "stream_sdiv_i8\t109\n",
            "stream_sdiv_neg1_i64_1024\t3825\n",
            "stream_sdiv_neg1_i64_1025\t4433\n",
            "stream_sdiv_scalar_i64_1024\t811\n",
            "stream_sdiv_scalar_i64_1025\t796\n",
            "stream_sext_i16_to_i32_1024\t8536\n",
            "stream_sext_i32_to_i64\t893\n",
            "stream_sext_i8_to_i32\t1053\n",
            "stream_sitofp_i32_to_f32\t568\n",
            "stream_sitofp_i8_to_f32\t583\n",
            "stream_trunc_i64_to_i32\t1066\n",
            "stream_trunc_i64_to_i8\t1118\n",
            "stream_udiv_3_u8_100\t37467\n",
            "stream_udiv_u64_1024\t815\n",
            "stream_udiv_u8_3\t280371\n",
            "stream_uitofp_u16_to_f32\t614\n",
            "stream_uitofp_u32_to_f32\t575\n",
            "stream_uitofp_u64_to_f64_256\t17659\n",
            "stream_wrapping_add_1_i16_5\t625195\n",
            "stream_wrapping_add_1_i32_1024\t22450\n",
            "stream_wrapping_add_1_i32_16\t379939\n",
            "stream_wrapping_add_1_i32_4\t774713\n",
            "stream_wrapping_add_1_i8_100\t52002\n",
            "stream_wrapping_add_1_i8_5\t622084\n",
            "stream_wrapping_add_i16\t4982\n",
            "stream_wrapping_add_i16_32\t155860\n",
            "stream_wrapping_add_i32\t2403\n",
            "stream_wrapping_add_i32_1024\t21416\n",
            "stream_wrapping_add_i32_16\t275088\n",
            "stream_wrapping_add_i8\t622\n",
            "stream_wrapping_add_i8_64\t67089\n",
            "stream_wrapping_add_i8_7\t445593\n",
            "stream_wrapping_add_scalar_i16_1024\t13414\n",
            "stream_wrapping_add_scalar_i32_1024\t22870\n",
            "stream_wrapping_mul_3_i64_3\t746547\n",
            "stream_wrapping_mul_3_i64_7\t506227\n",
            "stream_wrapping_mul_3_i8\t931\n",
            "stream_wrapping_mul_3_i8_100\t54377\n",
            "stream_wrapping_mul_i16_32\t188822\n",
            "stream_wrapping_sub_1_i8_100\t50684\n",
            "stream_xor_1_i8_100\t52687\n",
            "stream_zext_u32_to_i64\t846\n",
            "stream_zext_u8_to_i16\t1087\n",
            "sum_f32\t369\n",
            "sum_f32_15\t265393\n",
            "sum_f32_200\t18671\n",
            "sum_f32_256\t14735\n",
            "sum_f64\t431\n",
            "sum_i16_to_i32\t676\n",
            "sum_i16_to_i64\t774\n",
            "sum_i32\t632\n",
            "sum_i32_255\t19627\n",
            "sum_i32_to_i64\t775\n",
            "sum_i64\t986\n",
            "sum_u32_to_i64\t904\n",
            "sum_u8_to_i32\t685\n",
            "sum_u8_to_i64\t1164\n",
            "sum_wrap_i16\t16062\n",
            "sum_wrap_i16_4092\t19708\n",
            "sum_wrap_i16_to_i32\t1110\n",
            "sum_wrap_i32\t7927\n",
            "sum_wrap_i32_256\t194341\n",
            "sum_wrap_i32_257\t192626\n",
            "sum_wrap_i32_32\t594106\n",
            "sum_wrap_i32_4\t1072501\n",
            "sum_wrap_i32_4092\t14291\n",
            "sum_wrap_i32_to_i64\t1116\n",
            "sum_wrap_i64\t4015\n",
            "sum_wrap_i64_1024\t12833\n",
            "sum_wrap_i64_4092\t8092\n",
            "sum_wrap_i8\t1119\n",
            "sum_wrap_i8_128\t35479\n",
            "sum_wrap_i8_4092\t2220\n",
            "sum_wrap_i8_to_i16\t1160\n",
            "sum_wrap_i8_to_i32_1025\t8893\n",
            "sum_wrap_i8_to_i64\t1064\n",
            "sum_wrap_u16_to_i32\t957\n",
            "sum_wrap_u16_to_i64_1025\t7712\n",
            "sum_wrap_u8_to_i16\t925\n",
            "sum_wrap_u8_to_i32_1025\t8254\n",
            "sum_wrap_u8_to_i64\t2872\n",
            "sum_wrap_u8_to_i64_1024\t22764\n",
            "sum_wrap_u8_to_i64_1025\t20241\n",
            "tails_add_u16\t2085\n",
            "tails_add_u32\t1303\n",
            "tails_add_u8\t2096\n",
            "tails_sum_u16\t1119\n",
            "tails_sum_u32\t1119\n",
            "tails_sum_u8\t2697\n",
            "xor_3_i16\t1265983\n",
            "xor_3_i8\t1243781\n",
            "xor_5_i16\t1135074\n",
            "xor_5_i8\t1137656\n",
            "xor_disjoint_16\t395319\n",
            "xor_disjoint_4\t841751\n",
            "xor_overlap_16\t237012\n",
            "xor_overlap_4\t1206564\n",
            "xor_sum_disjoint_16\t197597\n",
            "xor_sum_disjoint_4\t661376\n",
            "xor_sum_overlap_16\t161374\n",
            "xor_sum_overlap_4\t711035\n",
        ));
        return;
    }
    let rounds: usize = args[1].parse().unwrap();
    assert!(rounds > 0);
    let name = args[2].as_str();
    let (ps, digest) = match name {
        "angle_atan2_f64" => run_f64_to_f64(rounds, 1000, 0, angle_atan2_f64),
        "block2_cos_f32" => run_f32_to_f32(rounds, 8192, 0, block2_cos_f32),
        "block2_sin_f32" => run_f32_to_f32(rounds, 8192, 0, block2_sin_f32),
        "block4_abs_f32" => run_f32_to_f32(rounds, 8192, 0, block4_abs_f32),
        "block4_acos_f32" => run_f32_to_f32(rounds, 8192, 0, block4_acos_f32),
        "block4_acosh_f32" => run_f32_to_f32(rounds, 8192, 1, block4_acosh_f32),
        "block4_asin_f32" => run_f32_to_f32(rounds, 8192, 0, block4_asin_f32),
        "block4_asinh_f32" => run_f32_to_f32(rounds, 8192, 0, block4_asinh_f32),
        "block4_atan2_f32" => run_f32_f32_to_f32(rounds, 8192, 0, block4_atan2_f32),
        "block4_atan_f32" => run_f32_to_f32(rounds, 8192, 0, block4_atan_f32),
        "block4_atanh_f32" => run_f32_to_f32(rounds, 8192, 0, block4_atanh_f32),
        "block4_ceil_f32" => run_f32_to_f32(rounds, 8192, 0, block4_ceil_f32),
        "block4_cos_f32" => run_f32_to_f32(rounds, 8192, 0, block4_cos_f32),
        "block4_cosh_f32" => run_f32_to_f32(rounds, 8192, 0, block4_cosh_f32),
        "block4_exp_f32" => run_f32_to_f32(rounds, 8192, 0, block4_exp_f32),
        "block4_exp_m1_f32" => run_f32_to_f32(rounds, 8192, 0, block4_exp_m1_f32),
        "block4_floor_f32" => run_f32_to_f32(rounds, 8192, 0, block4_floor_f32),
        "block4_ln_1p_f32" => run_f32_to_f32(rounds, 8192, 0, block4_ln_1p_f32),
        "block4_ln_f32" => run_f32_to_f32(rounds, 8192, 0, block4_ln_f32),
        "block4_logb_f32" => run_f32_to_f32(rounds, 8192, 0, block4_logb_f32),
        "block4_sin_f32" => run_f32_to_f32(rounds, 8192, 0, block4_sin_f32),
        "block4_sinh_f32" => run_f32_to_f32(rounds, 8192, 0, block4_sinh_f32),
        "block4_sqrt_f32" => run_f32_to_f32(rounds, 8192, 0, block4_sqrt_f32),
        "block4_tan_f32" => run_f32_to_f32(rounds, 8192, 0, block4_tan_f32),
        "block4_tanh_f32" => run_f32_to_f32(rounds, 8192, 0, block4_tanh_f32),
        "copy_two_i64" => run_i64_to_i64(rounds, 8192, 0, copy_two_i64),
        "fixed_abs_f32" => run_f32_to_f32(rounds, 1000, 0, fixed_abs_f32),
        "fixed_abs_f64" => run_f64_to_f64(rounds, 1000, 0, fixed_abs_f64),
        "fixed_acos_f32" => run_f32_to_f32(rounds, 1000, 0, fixed_acos_f32),
        "fixed_acos_f64" => run_f64_to_f64(rounds, 1000, 0, fixed_acos_f64),
        "fixed_acosh_f32" => run_f32_to_f32(rounds, 1000, 1, fixed_acosh_f32),
        "fixed_acosh_f64" => run_f64_to_f64(rounds, 1000, 1, fixed_acosh_f64),
        "fixed_asin_f32" => run_f32_to_f32(rounds, 1000, 0, fixed_asin_f32),
        "fixed_asin_f64" => run_f64_to_f64(rounds, 1000, 0, fixed_asin_f64),
        "fixed_asinh_f32" => run_f32_to_f32(rounds, 1000, 0, fixed_asinh_f32),
        "fixed_asinh_f64" => run_f64_to_f64(rounds, 1000, 0, fixed_asinh_f64),
        "fixed_atan2_f32" => run_f32_to_f32(rounds, 1000, 0, fixed_atan2_f32),
        "fixed_atan2_f64" => run_f64_to_f64(rounds, 1000, 0, fixed_atan2_f64),
        "fixed_atan_f32" => run_f32_to_f32(rounds, 1000, 0, fixed_atan_f32),
        "fixed_atan_f64" => run_f64_to_f64(rounds, 1000, 0, fixed_atan_f64),
        "fixed_atanh_f32" => run_f32_to_f32(rounds, 1000, 0, fixed_atanh_f32),
        "fixed_atanh_f64" => run_f64_to_f64(rounds, 1000, 0, fixed_atanh_f64),
        "fixed_cbrt_f32" => run_f32_to_f32(rounds, 1000, 0, fixed_cbrt_f32),
        "fixed_cbrt_f64" => run_f64_to_f64(rounds, 1000, 0, fixed_cbrt_f64),
        "fixed_ceil_f32" => run_f32_to_f32(rounds, 1000, 0, fixed_ceil_f32),
        "fixed_ceil_f64" => run_f64_to_f64(rounds, 1000, 0, fixed_ceil_f64),
        "fixed_copysign_f32" => run_f32_to_f32(rounds, 1000, 0, fixed_copysign_f32),
        "fixed_copysign_f64" => run_f64_to_f64(rounds, 1000, 0, fixed_copysign_f64),
        "fixed_cos_f32" => run_f32_to_f32(rounds, 1000, 0, fixed_cos_f32),
        "fixed_cos_f64" => run_f64_to_f64(rounds, 1000, 0, fixed_cos_f64),
        "fixed_cosh_f32" => run_f32_to_f32(rounds, 1000, 0, fixed_cosh_f32),
        "fixed_cosh_f64" => run_f64_to_f64(rounds, 1000, 0, fixed_cosh_f64),
        "fixed_exp10_f32" => run_f32_to_f32(rounds, 1000, 0, fixed_exp10_f32),
        "fixed_exp10_f64" => run_f64_to_f64(rounds, 1000, 0, fixed_exp10_f64),
        "fixed_exp2_f32" => run_f32_to_f32(rounds, 1000, 0, fixed_exp2_f32),
        "fixed_exp2_f64" => run_f64_to_f64(rounds, 1000, 0, fixed_exp2_f64),
        "fixed_exp_f32" => run_f32_to_f32(rounds, 1000, 0, fixed_exp_f32),
        "fixed_exp_f64" => run_f64_to_f64(rounds, 1000, 0, fixed_exp_f64),
        "fixed_exp_m1_f32" => run_f32_to_f32(rounds, 1000, 0, fixed_exp_m1_f32),
        "fixed_exp_m1_f64" => run_f64_to_f64(rounds, 1000, 0, fixed_exp_m1_f64),
        "fixed_fdim_f32" => run_f32_to_f32(rounds, 1000, 0, fixed_fdim_f32),
        "fixed_fdim_f64" => run_f64_to_f64(rounds, 1000, 0, fixed_fdim_f64),
        "fixed_floor_f32" => run_f32_to_f32(rounds, 1000, 0, fixed_floor_f32),
        "fixed_floor_f64" => run_f64_to_f64(rounds, 1000, 0, fixed_floor_f64),
        "fixed_fma_f32" => run_f32_to_f32(rounds, 1000, 0, fixed_fma_f32),
        "fixed_fma_f64" => run_f64_to_f64(rounds, 1000, 0, fixed_fma_f64),
        "fixed_fmod_f32" => run_f32_to_f32(rounds, 1000, 0, fixed_fmod_f32),
        "fixed_fmod_f64" => run_f64_to_f64(rounds, 1000, 0, fixed_fmod_f64),
        "fixed_hypot_f32" => run_f32_to_f32(rounds, 1000, 0, fixed_hypot_f32),
        "fixed_hypot_f64" => run_f64_to_f64(rounds, 1000, 0, fixed_hypot_f64),
        "fixed_ilogb_f32" => run_f32_to_i32(rounds, 1000, 0, fixed_ilogb_f32),
        "fixed_ilogb_f64" => run_f64_to_i32(rounds, 1000, 0, fixed_ilogb_f64),
        "fixed_ldexp_f32" => run_f32_i32_to_f32(rounds, 1000, 0, fixed_ldexp_f32),
        "fixed_ldexp_f64" => run_f64_i32_to_f64(rounds, 1000, 0, fixed_ldexp_f64),
        "fixed_ln_1p_f32" => run_f32_to_f32(rounds, 1000, 0, fixed_ln_1p_f32),
        "fixed_ln_1p_f64" => run_f64_to_f64(rounds, 1000, 0, fixed_ln_1p_f64),
        "fixed_ln_f32" => run_f32_to_f32(rounds, 1000, 0, fixed_ln_f32),
        "fixed_ln_f64" => run_f64_to_f64(rounds, 1000, 0, fixed_ln_f64),
        "fixed_log10_f32" => run_f32_to_f32(rounds, 1000, 0, fixed_log10_f32),
        "fixed_log10_f64" => run_f64_to_f64(rounds, 1000, 0, fixed_log10_f64),
        "fixed_log2_f32" => run_f32_to_f32(rounds, 1000, 0, fixed_log2_f32),
        "fixed_log2_f64" => run_f64_to_f64(rounds, 1000, 0, fixed_log2_f64),
        "fixed_max_f32" => run_f32_to_f32(rounds, 1000, 0, fixed_max_f32),
        "fixed_max_f64" => run_f64_to_f64(rounds, 1000, 0, fixed_max_f64),
        "fixed_min_f32" => run_f32_to_f32(rounds, 1000, 0, fixed_min_f32),
        "fixed_min_f64" => run_f64_to_f64(rounds, 1000, 0, fixed_min_f64),
        "fixed_modf_f32" => run_f32_to_f32_f32(rounds, 1000, 0, fixed_modf_f32),
        "fixed_modf_f64" => run_f64_to_f64_f64(rounds, 1000, 0, fixed_modf_f64),
        "fixed_nextafter_f32" => run_f32_to_f32(rounds, 1000, 0, fixed_nextafter_f32),
        "fixed_nextafter_f64" => run_f64_to_f64(rounds, 1000, 0, fixed_nextafter_f64),
        "fixed_powf_f32" => run_f32_to_f32(rounds, 1000, 0, fixed_powf_f32),
        "fixed_powf_f64" => run_f64_to_f64(rounds, 1000, 0, fixed_powf_f64),
        "fixed_round_even_f32" => run_f32_to_f32(rounds, 1000, 0, fixed_round_even_f32),
        "fixed_round_even_f64" => run_f64_to_f64(rounds, 1000, 0, fixed_round_even_f64),
        "fixed_round_f32" => run_f32_to_f32(rounds, 1000, 0, fixed_round_f32),
        "fixed_round_f64" => run_f64_to_f64(rounds, 1000, 0, fixed_round_f64),
        "fixed_sin_cos_f32" => run_f32_to_f32_f32(rounds, 1000, 0, fixed_sin_cos_f32),
        "fixed_sin_cos_f64" => run_f64_to_f64_f64(rounds, 1000, 0, fixed_sin_cos_f64),
        "fixed_sin_f32" => run_f32_to_f32(rounds, 1000, 0, fixed_sin_f32),
        "fixed_sin_f64" => run_f64_to_f64(rounds, 1000, 0, fixed_sin_f64),
        "fixed_sinh_f32" => run_f32_to_f32(rounds, 1000, 0, fixed_sinh_f32),
        "fixed_sinh_f64" => run_f64_to_f64(rounds, 1000, 0, fixed_sinh_f64),
        "fixed_sqrt_f32" => run_f32_to_f32(rounds, 1000, 0, fixed_sqrt_f32),
        "fixed_sqrt_f64" => run_f64_to_f64(rounds, 1000, 0, fixed_sqrt_f64),
        "fixed_tan_f32" => run_f32_to_f32(rounds, 1000, 0, fixed_tan_f32),
        "fixed_tan_f64" => run_f64_to_f64(rounds, 1000, 0, fixed_tan_f64),
        "fixed_tanh_f32" => run_f32_to_f32(rounds, 1000, 0, fixed_tanh_f32),
        "fixed_tanh_f64" => run_f64_to_f64(rounds, 1000, 0, fixed_tanh_f64),
        "fixed_trunc_f32" => run_f32_to_f32(rounds, 1000, 0, fixed_trunc_f32),
        "fixed_trunc_f64" => run_f64_to_f64(rounds, 1000, 0, fixed_trunc_f64),
        "index_acos_f32" => run_index_to_f32(rounds, 1000, 0, index_acos_f32),
        "index_acos_f64" => run_index_to_f64(rounds, 1000, 0, index_acos_f64),
        "index_acosh_f32" => run_index_to_f32(rounds, 1000, 1, index_acosh_f32),
        "index_acosh_f64" => run_index_to_f64(rounds, 1000, 1, index_acosh_f64),
        "index_asin_f32" => run_index_to_f32(rounds, 1000, 0, index_asin_f32),
        "index_asin_f64" => run_index_to_f64(rounds, 1000, 0, index_asin_f64),
        "index_asinh_f32" => run_index_to_f32(rounds, 1000, 0, index_asinh_f32),
        "index_asinh_f64" => run_index_to_f64(rounds, 1000, 0, index_asinh_f64),
        "index_atan2_f32" => run_index_to_f32(rounds, 1000, 0, index_atan2_f32),
        "index_atan2_f64" => run_index_to_f64(rounds, 1000, 0, index_atan2_f64),
        "index_atan_f32" => run_index_to_f32(rounds, 1000, 0, index_atan_f32),
        "index_atan_f64" => run_index_to_f64(rounds, 1000, 0, index_atan_f64),
        "index_atanh_f32" => run_index_to_f32(rounds, 1000, 0, index_atanh_f32),
        "index_atanh_f64" => run_index_to_f64(rounds, 1000, 0, index_atanh_f64),
        "index_cbrt_f32" => run_index_to_f32(rounds, 1000, 0, index_cbrt_f32),
        "index_cbrt_f64" => run_index_to_f64(rounds, 1000, 0, index_cbrt_f64),
        "index_cos_f32" => run_index_to_f32(rounds, 1000, 0, index_cos_f32),
        "index_cos_f64" => run_index_to_f64(rounds, 1000, 0, index_cos_f64),
        "index_cosh_f32" => run_index_to_f32(rounds, 1000, 0, index_cosh_f32),
        "index_cosh_f64" => run_index_to_f64(rounds, 1000, 0, index_cosh_f64),
        "index_exp10_f32" => run_index_to_f32(rounds, 1000, 0, index_exp10_f32),
        "index_exp10_f64" => run_index_to_f64(rounds, 1000, 0, index_exp10_f64),
        "index_exp2_f32" => run_index_to_f32(rounds, 1000, 0, index_exp2_f32),
        "index_exp2_f64" => run_index_to_f64(rounds, 1000, 0, index_exp2_f64),
        "index_exp_f32" => run_index_to_f32(rounds, 1000, 0, index_exp_f32),
        "index_exp_f64" => run_index_to_f64(rounds, 1000, 0, index_exp_f64),
        "index_exp_m1_f32" => run_index_to_f32(rounds, 1000, 0, index_exp_m1_f32),
        "index_exp_m1_f64" => run_index_to_f64(rounds, 1000, 0, index_exp_m1_f64),
        "index_ln_1p_f32" => run_index_to_f32(rounds, 1000, 0, index_ln_1p_f32),
        "index_ln_1p_f64" => run_index_to_f64(rounds, 1000, 0, index_ln_1p_f64),
        "index_ln_f32" => run_index_to_f32(rounds, 1000, 0, index_ln_f32),
        "index_ln_f64" => run_index_to_f64(rounds, 1000, 0, index_ln_f64),
        "index_log10_f32" => run_index_to_f32(rounds, 1000, 0, index_log10_f32),
        "index_log10_f64" => run_index_to_f64(rounds, 1000, 0, index_log10_f64),
        "index_log2_f32" => run_index_to_f32(rounds, 1000, 0, index_log2_f32),
        "index_log2_f64" => run_index_to_f64(rounds, 1000, 0, index_log2_f64),
        "index_round_f32" => run_index_to_f32(rounds, 1000, 0, index_round_f32),
        "index_round_f64" => run_index_to_f64(rounds, 1000, 0, index_round_f64),
        "index_sin_f32" => run_index_to_f32(rounds, 1000, 0, index_sin_f32),
        "index_sin_f64" => run_index_to_f64(rounds, 1000, 0, index_sin_f64),
        "index_sinh_f32" => run_index_to_f32(rounds, 1000, 0, index_sinh_f32),
        "index_sinh_f64" => run_index_to_f64(rounds, 1000, 0, index_sinh_f64),
        "index_sqrt_f32" => run_index_to_f32(rounds, 1000, 0, index_sqrt_f32),
        "index_sqrt_f64" => run_index_to_f64(rounds, 1000, 0, index_sqrt_f64),
        "index_tan_f32" => run_index_to_f32(rounds, 1000, 0, index_tan_f32),
        "index_tan_f64" => run_index_to_f64(rounds, 1000, 0, index_tan_f64),
        "index_tanh_f32" => run_index_to_f32(rounds, 1000, 0, index_tanh_f32),
        "index_tanh_f64" => run_index_to_f64(rounds, 1000, 0, index_tanh_f64),
        "map_abs_f32" => run_f32_to_f32(rounds, 8192, 0, map_abs_f32),
        "map_acos_f32" => run_f32_to_f32(rounds, 8192, 0, map_acos_f32),
        "map_acos_f64" => run_f64_to_f64(rounds, 8192, 0, map_acos_f64),
        "map_acosh_f32" => run_f32_to_f32(rounds, 8192, 1, map_acosh_f32),
        "map_acosh_f64" => run_f64_to_f64(rounds, 8192, 1, map_acosh_f64),
        "map_asin_f32" => run_f32_to_f32(rounds, 8192, 0, map_asin_f32),
        "map_asin_f64" => run_f64_to_f64(rounds, 8192, 0, map_asin_f64),
        "map_asinh_f32" => run_f32_to_f32(rounds, 8192, 0, map_asinh_f32),
        "map_asinh_f64" => run_f64_to_f64(rounds, 8192, 0, map_asinh_f64),
        "map_atan2_f32" => run_f32_to_f32(rounds, 8192, 0, map_atan2_f32),
        "map_atan2_f64" => run_f64_to_f64(rounds, 8192, 0, map_atan2_f64),
        "map_atan_f32" => run_f32_to_f32(rounds, 8192, 0, map_atan_f32),
        "map_atan_f64" => run_f64_to_f64(rounds, 8192, 0, map_atan_f64),
        "map_atanh_f32" => run_f32_to_f32(rounds, 8192, 0, map_atanh_f32),
        "map_atanh_f64" => run_f64_to_f64(rounds, 8192, 0, map_atanh_f64),
        "map_cbrt_f32" => run_f32_to_f32(rounds, 8192, 0, map_cbrt_f32),
        "map_cbrt_f64" => run_f64_to_f64(rounds, 8192, 0, map_cbrt_f64),
        "map_ceil_f32" => run_f32_to_f32(rounds, 8192, 0, map_ceil_f32),
        "map_cos_f32" => run_f32_to_f32(rounds, 8192, 0, map_cos_f32),
        "map_cos_f64" => run_f64_to_f64(rounds, 8192, 0, map_cos_f64),
        "map_cosh_f32" => run_f32_to_f32(rounds, 8192, 0, map_cosh_f32),
        "map_cosh_f64" => run_f64_to_f64(rounds, 8192, 0, map_cosh_f64),
        "map_exp10_f32" => run_f32_to_f32(rounds, 8192, 0, map_exp10_f32),
        "map_exp10_f64" => run_f64_to_f64(rounds, 8192, 0, map_exp10_f64),
        "map_exp2_f32" => run_f32_to_f32(rounds, 8192, 0, map_exp2_f32),
        "map_exp2_f64" => run_f64_to_f64(rounds, 8192, 0, map_exp2_f64),
        "map_exp_f32" => run_f32_to_f32(rounds, 8192, 0, map_exp_f32),
        "map_exp_f64" => run_f64_to_f64(rounds, 8192, 0, map_exp_f64),
        "map_exp_m1_f32" => run_f32_to_f32(rounds, 8192, 0, map_exp_m1_f32),
        "map_exp_m1_f64" => run_f64_to_f64(rounds, 8192, 0, map_exp_m1_f64),
        "map_floor_f32" => run_f32_to_f32(rounds, 8192, 0, map_floor_f32),
        "map_hypot_f32" => run_f32_to_f32(rounds, 8192, 0, map_hypot_f32),
        "map_hypot_f64" => run_f64_to_f64(rounds, 8192, 0, map_hypot_f64),
        "map_ln_1p_f32" => run_f32_to_f32(rounds, 8192, 0, map_ln_1p_f32),
        "map_ln_1p_f64" => run_f64_to_f64(rounds, 8192, 0, map_ln_1p_f64),
        "map_ln_f32" => run_f32_to_f32(rounds, 8192, 0, map_ln_f32),
        "map_ln_f64" => run_f64_to_f64(rounds, 8192, 0, map_ln_f64),
        "map_log10_f32" => run_f32_to_f32(rounds, 8192, 0, map_log10_f32),
        "map_log10_f64" => run_f64_to_f64(rounds, 8192, 0, map_log10_f64),
        "map_log2_f32" => run_f32_to_f32(rounds, 8192, 0, map_log2_f32),
        "map_log2_f64" => run_f64_to_f64(rounds, 8192, 0, map_log2_f64),
        "map_logb_f32" => run_f32_to_f32(rounds, 8192, 0, map_logb_f32),
        "map_nextafter_f32" => run_f32_to_f32(rounds, 8192, 0, map_nextafter_f32),
        "map_nextafter_f64" => run_f64_to_f64(rounds, 8192, 0, map_nextafter_f64),
        "map_powf_f32" => run_f32_to_f32(rounds, 8192, 0, map_powf_f32),
        "map_powf_f64" => run_f64_to_f64(rounds, 8192, 0, map_powf_f64),
        "map_remainder_f32" => run_f32_to_f32(rounds, 8192, 0, map_remainder_f32),
        "map_remainder_f64" => run_f64_to_f64(rounds, 8192, 0, map_remainder_f64),
        "map_sin_f32" => run_f32_to_f32(rounds, 8192, 0, map_sin_f32),
        "map_sin_f64" => run_f64_to_f64(rounds, 8192, 0, map_sin_f64),
        "map_sinh_f32" => run_f32_to_f32(rounds, 8192, 0, map_sinh_f32),
        "map_sinh_f64" => run_f64_to_f64(rounds, 8192, 0, map_sinh_f64),
        "map_sqrt_f32" => run_f32_to_f32(rounds, 8192, 0, map_sqrt_f32),
        "map_tan_f32" => run_f32_to_f32(rounds, 8192, 0, map_tan_f32),
        "map_tan_f64" => run_f64_to_f64(rounds, 8192, 0, map_tan_f64),
        "map_tanh_f32" => run_f32_to_f32(rounds, 8192, 0, map_tanh_f32),
        "map_tanh_f64" => run_f64_to_f64(rounds, 8192, 0, map_tanh_f64),
        "pair_acos_f32" => run_f32_f32_to_f32(rounds, 10000, 0, pair_acos_f32),
        "pair_acos_f64" => run_f64_f64_to_f64(rounds, 10000, 0, pair_acos_f64),
        "pair_asin_f32" => run_f32_f32_to_f32(rounds, 10000, 0, pair_asin_f32),
        "pair_asin_f64" => run_f64_f64_to_f64(rounds, 10000, 0, pair_asin_f64),
        "pair_atan_f32" => run_f32_f32_to_f32(rounds, 10000, 0, pair_atan_f32),
        "pair_atan_f64" => run_f64_f64_to_f64(rounds, 10000, 0, pair_atan_f64),
        "pair_cbrt_f32" => run_f32_f32_to_f32(rounds, 10000, 0, pair_cbrt_f32),
        "pair_cbrt_f64" => run_f64_f64_to_f64(rounds, 10000, 0, pair_cbrt_f64),
        "pair_cos_f32" => run_f32_f32_to_f32(rounds, 10000, 0, pair_cos_f32),
        "pair_cos_f64" => run_f64_f64_to_f64(rounds, 10000, 0, pair_cos_f64),
        "pair_exp_f32" => run_f32_f32_to_f32(rounds, 10000, 0, pair_exp_f32),
        "pair_exp_f64" => run_f64_f64_to_f64(rounds, 10000, 0, pair_exp_f64),
        "pair_sin_f32" => run_f32_f32_to_f32(rounds, 10000, 0, pair_sin_f32),
        "pair_sin_f64" => run_f64_f64_to_f64(rounds, 10000, 0, pair_sin_f64),
        "pair_sinh_f32" => run_f32_f32_to_f32(rounds, 10000, 0, pair_sinh_f32),
        "pair_sinh_f64" => run_f64_f64_to_f64(rounds, 10000, 0, pair_sinh_f64),
        "power_powf_f32" => run_f32_to_f32(rounds, 1000, 0, power_powf_f32),
        "power_powf_f64" => run_f64_to_f64(rounds, 1000, 0, power_powf_f64),
        "anisotropic_step" => time_anisotropic_step(rounds),
        "bilateral_2" => time_bilateral_2(rounds),
        "bilateral_4" => time_bilateral_4(rounds),
        "box_mean" => time_box_mean(rounds),
        "bytes_equal15_first" => compare_blocks(rounds, 15, 0, bytes_equal15),
        "bytes_equal15_last" => compare_blocks(rounds, 15, 14, bytes_equal15),
        "bytes_equal15_mid" => compare_blocks(rounds, 15, 7, bytes_equal15),
        "bytes_equal15_none" => compare_blocks(rounds, 15, 15, bytes_equal15),
        "bytes_equal16_first" => compare_blocks(rounds, 16, 0, bytes_equal16),
        "bytes_equal16_last" => compare_blocks(rounds, 16, 15, bytes_equal16),
        "bytes_equal16_mid" => compare_blocks(rounds, 16, 8, bytes_equal16),
        "bytes_equal16_none" => compare_blocks(rounds, 16, 16, bytes_equal16),
        "bytes_equal1_first" => compare_blocks(rounds, 1, 0, bytes_equal1),
        "bytes_equal1_none" => compare_blocks(rounds, 1, 1, bytes_equal1),
        "bytes_equal2_first" => compare_blocks(rounds, 2, 0, bytes_equal2),
        "bytes_equal2_mid" => compare_blocks(rounds, 2, 1, bytes_equal2),
        "bytes_equal2_none" => compare_blocks(rounds, 2, 2, bytes_equal2),
        "bytes_equal31_first" => compare_blocks(rounds, 31, 0, bytes_equal31),
        "bytes_equal31_last" => compare_blocks(rounds, 31, 30, bytes_equal31),
        "bytes_equal31_mid" => compare_blocks(rounds, 31, 15, bytes_equal31),
        "bytes_equal31_none" => compare_blocks(rounds, 31, 31, bytes_equal31),
        "bytes_equal32_first" => compare_blocks(rounds, 32, 0, bytes_equal32),
        "bytes_equal32_last" => compare_blocks(rounds, 32, 31, bytes_equal32),
        "bytes_equal32_mid" => compare_blocks(rounds, 32, 16, bytes_equal32),
        "bytes_equal32_none" => compare_blocks(rounds, 32, 32, bytes_equal32),
        "bytes_equal3_first" => compare_blocks(rounds, 3, 0, bytes_equal3),
        "bytes_equal3_last" => compare_blocks(rounds, 3, 2, bytes_equal3),
        "bytes_equal3_mid" => compare_blocks(rounds, 3, 1, bytes_equal3),
        "bytes_equal3_none" => compare_blocks(rounds, 3, 3, bytes_equal3),
        "bytes_equal4_first" => compare_blocks(rounds, 4, 0, bytes_equal4),
        "bytes_equal4_last" => compare_blocks(rounds, 4, 3, bytes_equal4),
        "bytes_equal4_mid" => compare_blocks(rounds, 4, 2, bytes_equal4),
        "bytes_equal4_none" => compare_blocks(rounds, 4, 4, bytes_equal4),
        "bytes_equal5_first" => compare_blocks(rounds, 5, 0, bytes_equal5),
        "bytes_equal5_last" => compare_blocks(rounds, 5, 4, bytes_equal5),
        "bytes_equal5_mid" => compare_blocks(rounds, 5, 2, bytes_equal5),
        "bytes_equal5_none" => compare_blocks(rounds, 5, 5, bytes_equal5),
        "bytes_equal63_first" => compare_blocks(rounds, 63, 0, bytes_equal63),
        "bytes_equal63_last" => compare_blocks(rounds, 63, 62, bytes_equal63),
        "bytes_equal63_mid" => compare_blocks(rounds, 63, 31, bytes_equal63),
        "bytes_equal63_none" => compare_blocks(rounds, 63, 63, bytes_equal63),
        "bytes_equal64_first" => compare_blocks(rounds, 64, 0, bytes_equal64),
        "bytes_equal64_last" => compare_blocks(rounds, 64, 63, bytes_equal64),
        "bytes_equal64_mid" => compare_blocks(rounds, 64, 32, bytes_equal64),
        "bytes_equal64_none" => compare_blocks(rounds, 64, 64, bytes_equal64),
        "bytes_equal6_first" => compare_blocks(rounds, 6, 0, bytes_equal6),
        "bytes_equal6_last" => compare_blocks(rounds, 6, 5, bytes_equal6),
        "bytes_equal6_mid" => compare_blocks(rounds, 6, 3, bytes_equal6),
        "bytes_equal6_none" => compare_blocks(rounds, 6, 6, bytes_equal6),
        "bytes_equal7_first" => compare_blocks(rounds, 7, 0, bytes_equal7),
        "bytes_equal7_last" => compare_blocks(rounds, 7, 6, bytes_equal7),
        "bytes_equal7_mid" => compare_blocks(rounds, 7, 3, bytes_equal7),
        "bytes_equal7_none" => compare_blocks(rounds, 7, 7, bytes_equal7),
        "bytes_equal8_first" => compare_blocks(rounds, 8, 0, bytes_equal8),
        "bytes_equal8_last" => compare_blocks(rounds, 8, 7, bytes_equal8),
        "bytes_equal8_mid" => compare_blocks(rounds, 8, 4, bytes_equal8),
        "bytes_equal8_none" => compare_blocks(rounds, 8, 8, bytes_equal8),
        "bytes_greater15_first" => compare_blocks(rounds, 15, 0, bytes_greater15),
        "bytes_greater15_last" => compare_blocks(rounds, 15, 14, bytes_greater15),
        "bytes_greater15_mid" => compare_blocks(rounds, 15, 7, bytes_greater15),
        "bytes_greater15_none" => compare_blocks(rounds, 15, 15, bytes_greater15),
        "bytes_greater16_first" => compare_blocks(rounds, 16, 0, bytes_greater16),
        "bytes_greater16_last" => compare_blocks(rounds, 16, 15, bytes_greater16),
        "bytes_greater16_mid" => compare_blocks(rounds, 16, 8, bytes_greater16),
        "bytes_greater16_none" => compare_blocks(rounds, 16, 16, bytes_greater16),
        "bytes_greater1_first" => compare_blocks(rounds, 1, 0, bytes_greater1),
        "bytes_greater1_none" => compare_blocks(rounds, 1, 1, bytes_greater1),
        "bytes_greater2_first" => compare_blocks(rounds, 2, 0, bytes_greater2),
        "bytes_greater2_mid" => compare_blocks(rounds, 2, 1, bytes_greater2),
        "bytes_greater2_none" => compare_blocks(rounds, 2, 2, bytes_greater2),
        "bytes_greater31_first" => compare_blocks(rounds, 31, 0, bytes_greater31),
        "bytes_greater31_last" => compare_blocks(rounds, 31, 30, bytes_greater31),
        "bytes_greater31_mid" => compare_blocks(rounds, 31, 15, bytes_greater31),
        "bytes_greater31_none" => compare_blocks(rounds, 31, 31, bytes_greater31),
        "bytes_greater32_first" => compare_blocks(rounds, 32, 0, bytes_greater32),
        "bytes_greater32_last" => compare_blocks(rounds, 32, 31, bytes_greater32),
        "bytes_greater32_mid" => compare_blocks(rounds, 32, 16, bytes_greater32),
        "bytes_greater32_none" => compare_blocks(rounds, 32, 32, bytes_greater32),
        "bytes_greater3_first" => compare_blocks(rounds, 3, 0, bytes_greater3),
        "bytes_greater3_last" => compare_blocks(rounds, 3, 2, bytes_greater3),
        "bytes_greater3_mid" => compare_blocks(rounds, 3, 1, bytes_greater3),
        "bytes_greater3_none" => compare_blocks(rounds, 3, 3, bytes_greater3),
        "bytes_greater4_first" => compare_blocks(rounds, 4, 0, bytes_greater4),
        "bytes_greater4_last" => compare_blocks(rounds, 4, 3, bytes_greater4),
        "bytes_greater4_mid" => compare_blocks(rounds, 4, 2, bytes_greater4),
        "bytes_greater4_none" => compare_blocks(rounds, 4, 4, bytes_greater4),
        "bytes_greater5_first" => compare_blocks(rounds, 5, 0, bytes_greater5),
        "bytes_greater5_last" => compare_blocks(rounds, 5, 4, bytes_greater5),
        "bytes_greater5_mid" => compare_blocks(rounds, 5, 2, bytes_greater5),
        "bytes_greater5_none" => compare_blocks(rounds, 5, 5, bytes_greater5),
        "bytes_greater63_first" => compare_blocks(rounds, 63, 0, bytes_greater63),
        "bytes_greater63_last" => compare_blocks(rounds, 63, 62, bytes_greater63),
        "bytes_greater63_mid" => compare_blocks(rounds, 63, 31, bytes_greater63),
        "bytes_greater63_none" => compare_blocks(rounds, 63, 63, bytes_greater63),
        "bytes_greater64_first" => compare_blocks(rounds, 64, 0, bytes_greater64),
        "bytes_greater64_last" => compare_blocks(rounds, 64, 63, bytes_greater64),
        "bytes_greater64_mid" => compare_blocks(rounds, 64, 32, bytes_greater64),
        "bytes_greater64_none" => compare_blocks(rounds, 64, 64, bytes_greater64),
        "bytes_greater6_first" => compare_blocks(rounds, 6, 0, bytes_greater6),
        "bytes_greater6_last" => compare_blocks(rounds, 6, 5, bytes_greater6),
        "bytes_greater6_mid" => compare_blocks(rounds, 6, 3, bytes_greater6),
        "bytes_greater6_none" => compare_blocks(rounds, 6, 6, bytes_greater6),
        "bytes_greater7_first" => compare_blocks(rounds, 7, 0, bytes_greater7),
        "bytes_greater7_last" => compare_blocks(rounds, 7, 6, bytes_greater7),
        "bytes_greater7_mid" => compare_blocks(rounds, 7, 3, bytes_greater7),
        "bytes_greater7_none" => compare_blocks(rounds, 7, 7, bytes_greater7),
        "bytes_greater8_first" => compare_blocks(rounds, 8, 0, bytes_greater8),
        "bytes_greater8_last" => compare_blocks(rounds, 8, 7, bytes_greater8),
        "bytes_greater8_mid" => compare_blocks(rounds, 8, 4, bytes_greater8),
        "bytes_greater8_none" => compare_blocks(rounds, 8, 8, bytes_greater8),
        "bytes_less15_first" => compare_blocks(rounds, 15, 0, bytes_less15),
        "bytes_less15_last" => compare_blocks(rounds, 15, 14, bytes_less15),
        "bytes_less15_mid" => compare_blocks(rounds, 15, 7, bytes_less15),
        "bytes_less15_none" => compare_blocks(rounds, 15, 15, bytes_less15),
        "bytes_less16_first" => compare_blocks(rounds, 16, 0, bytes_less16),
        "bytes_less16_last" => compare_blocks(rounds, 16, 15, bytes_less16),
        "bytes_less16_mid" => compare_blocks(rounds, 16, 8, bytes_less16),
        "bytes_less16_none" => compare_blocks(rounds, 16, 16, bytes_less16),
        "bytes_less1_first" => compare_blocks(rounds, 1, 0, bytes_less1),
        "bytes_less1_none" => compare_blocks(rounds, 1, 1, bytes_less1),
        "bytes_less2_first" => compare_blocks(rounds, 2, 0, bytes_less2),
        "bytes_less2_mid" => compare_blocks(rounds, 2, 1, bytes_less2),
        "bytes_less2_none" => compare_blocks(rounds, 2, 2, bytes_less2),
        "bytes_less31_first" => compare_blocks(rounds, 31, 0, bytes_less31),
        "bytes_less31_last" => compare_blocks(rounds, 31, 30, bytes_less31),
        "bytes_less31_mid" => compare_blocks(rounds, 31, 15, bytes_less31),
        "bytes_less31_none" => compare_blocks(rounds, 31, 31, bytes_less31),
        "bytes_less32_first" => compare_blocks(rounds, 32, 0, bytes_less32),
        "bytes_less32_last" => compare_blocks(rounds, 32, 31, bytes_less32),
        "bytes_less32_mid" => compare_blocks(rounds, 32, 16, bytes_less32),
        "bytes_less32_none" => compare_blocks(rounds, 32, 32, bytes_less32),
        "bytes_less3_first" => compare_blocks(rounds, 3, 0, bytes_less3),
        "bytes_less3_last" => compare_blocks(rounds, 3, 2, bytes_less3),
        "bytes_less3_mid" => compare_blocks(rounds, 3, 1, bytes_less3),
        "bytes_less3_none" => compare_blocks(rounds, 3, 3, bytes_less3),
        "bytes_less4_first" => compare_blocks(rounds, 4, 0, bytes_less4),
        "bytes_less4_last" => compare_blocks(rounds, 4, 3, bytes_less4),
        "bytes_less4_mid" => compare_blocks(rounds, 4, 2, bytes_less4),
        "bytes_less4_none" => compare_blocks(rounds, 4, 4, bytes_less4),
        "bytes_less5_first" => compare_blocks(rounds, 5, 0, bytes_less5),
        "bytes_less5_last" => compare_blocks(rounds, 5, 4, bytes_less5),
        "bytes_less5_mid" => compare_blocks(rounds, 5, 2, bytes_less5),
        "bytes_less5_none" => compare_blocks(rounds, 5, 5, bytes_less5),
        "bytes_less63_first" => compare_blocks(rounds, 63, 0, bytes_less63),
        "bytes_less63_last" => compare_blocks(rounds, 63, 62, bytes_less63),
        "bytes_less63_mid" => compare_blocks(rounds, 63, 31, bytes_less63),
        "bytes_less63_none" => compare_blocks(rounds, 63, 63, bytes_less63),
        "bytes_less64_first" => compare_blocks(rounds, 64, 0, bytes_less64),
        "bytes_less64_last" => compare_blocks(rounds, 64, 63, bytes_less64),
        "bytes_less64_mid" => compare_blocks(rounds, 64, 32, bytes_less64),
        "bytes_less64_none" => compare_blocks(rounds, 64, 64, bytes_less64),
        "bytes_less6_first" => compare_blocks(rounds, 6, 0, bytes_less6),
        "bytes_less6_last" => compare_blocks(rounds, 6, 5, bytes_less6),
        "bytes_less6_mid" => compare_blocks(rounds, 6, 3, bytes_less6),
        "bytes_less6_none" => compare_blocks(rounds, 6, 6, bytes_less6),
        "bytes_less7_first" => compare_blocks(rounds, 7, 0, bytes_less7),
        "bytes_less7_last" => compare_blocks(rounds, 7, 6, bytes_less7),
        "bytes_less7_mid" => compare_blocks(rounds, 7, 3, bytes_less7),
        "bytes_less7_none" => compare_blocks(rounds, 7, 7, bytes_less7),
        "bytes_less8_first" => compare_blocks(rounds, 8, 0, bytes_less8),
        "bytes_less8_last" => compare_blocks(rounds, 8, 7, bytes_less8),
        "bytes_less8_mid" => compare_blocks(rounds, 8, 4, bytes_less8),
        "bytes_less8_none" => compare_blocks(rounds, 8, 8, bytes_less8),
        "column_sums_f32" => time_column_sums_f32(rounds),
        "column_sums_f64" => time_column_sums_f64(rounds),
        "compact_count_f32" => time_compact_count_f32(rounds),
        "compact_count_f64" => time_compact_count_f64(rounds),
        "compact_count_i32" => time_compact_count_i32(rounds),
        "compact_count_i64" => time_compact_count_i64(rounds),
        "compact_count_u16" => time_compact_count_u16(rounds),
        "compact_count_u8" => time_compact_count_u8(rounds),
        "compact_f32" => time_compact_f32(rounds),
        "compact_f64" => time_compact_f64(rounds),
        "compact_i32" => time_compact_i32(rounds),
        "compact_i64" => time_compact_i64(rounds),
        "compact_pair_f32" => time_compact_pair_f32(rounds),
        "compact_pair_f64" => time_compact_pair_f64(rounds),
        "compact_pair_i32" => time_compact_pair_i32(rounds),
        "compact_pair_i64" => time_compact_pair_i64(rounds),
        "compact_pair_u16" => time_compact_pair_u16(rounds),
        "compact_pair_u8" => time_compact_pair_u8(rounds),
        "compact_u16" => time_compact_u16(rounds),
        "compact_u8" => time_compact_u8(rounds),
        "convert_add_u16_to_u32" => time_convert_add_u16_to_u32(rounds),
        "convert_add_u16_to_u64" => time_convert_add_u16_to_u64(rounds),
        "convert_add_u16_to_u8" => time_convert_add_u16_to_u8(rounds),
        "convert_add_u32_to_u16" => time_convert_add_u32_to_u16(rounds),
        "convert_add_u32_to_u64" => time_convert_add_u32_to_u64(rounds),
        "convert_add_u32_to_u8" => time_convert_add_u32_to_u8(rounds),
        "convert_add_u64_to_u16" => time_convert_add_u64_to_u16(rounds),
        "convert_add_u64_to_u32" => time_convert_add_u64_to_u32(rounds),
        "convert_add_u64_to_u8" => time_convert_add_u64_to_u8(rounds),
        "convert_add_u8_to_u16" => time_convert_add_u8_to_u16(rounds),
        "convert_add_u8_to_u32" => time_convert_add_u8_to_u32(rounds),
        "convert_add_u8_to_u64" => time_convert_add_u8_to_u64(rounds),
        "convert_u16_to_u32" => time_convert_u16_to_u32(rounds),
        "convert_u16_to_u64" => time_convert_u16_to_u64(rounds),
        "convert_u16_to_u8" => time_convert_u16_to_u8(rounds),
        "convert_u32_to_u16" => time_convert_u32_to_u16(rounds),
        "convert_u32_to_u64" => time_convert_u32_to_u64(rounds),
        "convert_u32_to_u8" => time_convert_u32_to_u8(rounds),
        "convert_u64_to_u16" => time_convert_u64_to_u16(rounds),
        "convert_u64_to_u32" => time_convert_u64_to_u32(rounds),
        "convert_u64_to_u8" => time_convert_u64_to_u8(rounds),
        "convert_u8_to_u16" => time_convert_u8_to_u16(rounds),
        "convert_u8_to_u32" => time_convert_u8_to_u32(rounds),
        "convert_u8_to_u64" => time_convert_u8_to_u64(rounds),
        "corner_response" => time_corner_response(rounds),
        "diffuse_error" => time_diffuse_error(rounds),
        "dilate_square" => time_dilate_square(rounds),
        "divide_5_u64" => time_divide_5_u64(rounds),
        "dot_i16_i16_to_i32" => fold_i16_i16_to_i32(rounds, 8192, dot_i16_i16_to_i32),
        "dot_i16_i16_to_i32_1024" => fold_i16_i16_to_i32(rounds, 1024, dot_i16_i16_to_i32_1024),
        "dot_i16_i16_to_i64" => fold_i16_i16_to_i64(rounds, 8192, dot_i16_i16_to_i64),
        "dot_i16_u16_to_i32_1024" => fold_i16_u16_to_i32(rounds, 1024, dot_i16_u16_to_i32_1024),
        "dot_i32_i32" => fold_i32_i32_to_i32(rounds, 8192, dot_i32_i32),
        "dot_i64_i64" => fold_i64_i64_to_i64(rounds, 8192, dot_i64_i64),
        "dot_i8_i8_to_i32" => fold_i8_i8_to_i32(rounds, 8192, dot_i8_i8_to_i32),
        "dot_i8_i8_to_i32_1024" => fold_i8_i8_to_i32(rounds, 1024, dot_i8_i8_to_i32_1024),
        "dot_i8_u8_to_i32" => fold_i8_u8_to_i32(rounds, 8192, dot_i8_u8_to_i32),
        "dot_i8_u8_to_i32_1024" => fold_i8_u8_to_i32(rounds, 1024, dot_i8_u8_to_i32_1024),
        "dot_mul_u16_u16_to_i32_1024" => {
            fold_u16_u16_to_i32(rounds, 1024, dot_mul_u16_u16_to_i32_1024)
        }
        "dot_u8_i8_to_i32" => fold_u8_i8_to_i32(rounds, 8192, dot_u8_i8_to_i32),
        "dot_u8_u8_to_i32" => fold_u8_u8_to_i32(rounds, 8192, dot_u8_u8_to_i32),
        "dot_wrap_i16_u16_to_i32" => fold_i16_u16_to_i32(rounds, 8192, dot_wrap_i16_u16_to_i32),
        "dot_wrap_i8_i8_to_i64" => fold_i8_i8_to_i64(rounds, 8192, dot_wrap_i8_i8_to_i64),
        "dot_wrap_i8_i8_to_i64_1024" => fold_i8_i8_to_i64(rounds, 1024, dot_wrap_i8_i8_to_i64_1024),
        "dot_wrap_u16_u16_to_i32" => fold_u16_u16_to_i32(rounds, 8192, dot_wrap_u16_u16_to_i32),
        "dot_wrap_u16_u16_to_i64" => fold_u16_u16_to_i64(rounds, 8192, dot_wrap_u16_u16_to_i64),
        "dot_wrap_u8_u8_to_i16" => fold_u8_u8_to_i16(rounds, 8192, dot_wrap_u8_u8_to_i16),
        "dot_wrap_u8_u8_to_i32" => fold_u8_u8_to_i32(rounds, 8192, dot_wrap_u8_u8_to_i32),
        "dot_wrap_u8_u8_to_i64" => fold_u8_u8_to_i64(rounds, 8192, dot_wrap_u8_u8_to_i64),
        "dot_wrapmul_i16_i16" => fold_i16_i16_to_i16(rounds, 8192, dot_wrapmul_i16_i16),
        "dot_wrapmul_i8_i8" => fold_i8_i8_to_i8(rounds, 8192, dot_wrapmul_i8_i8),
        "dot_wrapmul_i8_i8_to_i32" => fold_i8_i8_to_i32(rounds, 8192, dot_wrapmul_i8_i8_to_i32),
        "dot_wrapmul_i8_i8_to_i32_1024" => {
            fold_i8_i8_to_i32(rounds, 1024, dot_wrapmul_i8_i8_to_i32_1024)
        }
        "dot_wrapmul_i8_u8_to_i32_1024" => {
            fold_i8_u8_to_i32(rounds, 1024, dot_wrapmul_i8_u8_to_i32_1024)
        }
        "dot_wrapmul_u16_u16_to_i32_1024" => {
            fold_u16_u16_to_i32(rounds, 1024, dot_wrapmul_u16_u16_to_i32_1024)
        }
        "dot_wrapmul_u8_i8_to_i32_1024" => {
            fold_u8_i8_to_i32(rounds, 1024, dot_wrapmul_u8_i8_to_i32_1024)
        }
        "dot_wrapmul_u8_u8_to_i32" => fold_u8_u8_to_i32(rounds, 8192, dot_wrapmul_u8_u8_to_i32),
        "dot_wrapmul_u8_u8_to_i32_1000" => {
            fold_u8_u8_to_i32(rounds, 1000, dot_wrapmul_u8_u8_to_i32_1000)
        }
        "dot_wrapmul_u8_u8_to_i32_1024" => {
            fold_u8_u8_to_i32(rounds, 1024, dot_wrapmul_u8_u8_to_i32_1024)
        }
        "double_filter_f32" => time_double_filter_f32(rounds),
        "double_filter_f64" => time_double_filter_f64(rounds),
        "double_filter_i32" => time_double_filter_i32(rounds),
        "double_filter_i64" => time_double_filter_i64(rounds),
        "double_filter_u16" => time_double_filter_u16(rounds),
        "double_filter_u8" => time_double_filter_u8(rounds),
        "expand_f32" => time_expand_f32(rounds),
        "expand_f64" => time_expand_f64(rounds),
        "expand_i32" => time_expand_i32(rounds),
        "expand_i64" => time_expand_i64(rounds),
        "expand_u16" => time_expand_u16(rounds),
        "expand_u8" => time_expand_u8(rounds),
        "find_zero_u16_first_10" => scan1_u16(rounds, 10, 0, find_zero_u16),
        "find_zero_u16_first_16" => scan1_u16(rounds, 16, 0, find_zero_u16),
        "find_zero_u16_first_256" => scan1_u16(rounds, 256, 0, find_zero_u16),
        "find_zero_u16_first_28" => scan1_u16(rounds, 28, 0, find_zero_u16),
        "find_zero_u16_first_51" => scan1_u16(rounds, 51, 0, find_zero_u16),
        "find_zero_u16_first_999" => scan1_u16(rounds, 999, 0, find_zero_u16),
        "find_zero_u16_middle_10" => scan1_u16(rounds, 10, 5, find_zero_u16),
        "find_zero_u16_middle_16" => scan1_u16(rounds, 16, 8, find_zero_u16),
        "find_zero_u16_middle_256" => scan1_u16(rounds, 256, 128, find_zero_u16),
        "find_zero_u16_middle_28" => scan1_u16(rounds, 28, 14, find_zero_u16),
        "find_zero_u16_middle_51" => scan1_u16(rounds, 51, 25, find_zero_u16),
        "find_zero_u16_middle_999" => scan1_u16(rounds, 999, 499, find_zero_u16),
        "find_zero_u16_none_10" => scan1_u16(rounds, 10, 10, find_zero_u16),
        "find_zero_u16_none_16" => scan1_u16(rounds, 16, 16, find_zero_u16),
        "find_zero_u16_none_256" => scan1_u16(rounds, 256, 256, find_zero_u16),
        "find_zero_u16_none_28" => scan1_u16(rounds, 28, 28, find_zero_u16),
        "find_zero_u16_none_51" => scan1_u16(rounds, 51, 51, find_zero_u16),
        "find_zero_u16_none_999" => scan1_u16(rounds, 999, 999, find_zero_u16),
        "find_zero_u32_first_10" => scan1_u32(rounds, 10, 0, find_zero_u32),
        "find_zero_u32_first_16" => scan1_u32(rounds, 16, 0, find_zero_u32),
        "find_zero_u32_first_256" => scan1_u32(rounds, 256, 0, find_zero_u32),
        "find_zero_u32_first_28" => scan1_u32(rounds, 28, 0, find_zero_u32),
        "find_zero_u32_first_51" => scan1_u32(rounds, 51, 0, find_zero_u32),
        "find_zero_u32_first_999" => scan1_u32(rounds, 999, 0, find_zero_u32),
        "find_zero_u32_middle_10" => scan1_u32(rounds, 10, 5, find_zero_u32),
        "find_zero_u32_middle_16" => scan1_u32(rounds, 16, 8, find_zero_u32),
        "find_zero_u32_middle_256" => scan1_u32(rounds, 256, 128, find_zero_u32),
        "find_zero_u32_middle_28" => scan1_u32(rounds, 28, 14, find_zero_u32),
        "find_zero_u32_middle_51" => scan1_u32(rounds, 51, 25, find_zero_u32),
        "find_zero_u32_middle_999" => scan1_u32(rounds, 999, 499, find_zero_u32),
        "find_zero_u32_none_10" => scan1_u32(rounds, 10, 10, find_zero_u32),
        "find_zero_u32_none_16" => scan1_u32(rounds, 16, 16, find_zero_u32),
        "find_zero_u32_none_256" => scan1_u32(rounds, 256, 256, find_zero_u32),
        "find_zero_u32_none_28" => scan1_u32(rounds, 28, 28, find_zero_u32),
        "find_zero_u32_none_51" => scan1_u32(rounds, 51, 51, find_zero_u32),
        "find_zero_u32_none_999" => scan1_u32(rounds, 999, 999, find_zero_u32),
        "find_zero_u64_first_10" => scan1_u64(rounds, 10, 0, find_zero_u64),
        "find_zero_u64_first_16" => scan1_u64(rounds, 16, 0, find_zero_u64),
        "find_zero_u64_first_256" => scan1_u64(rounds, 256, 0, find_zero_u64),
        "find_zero_u64_first_28" => scan1_u64(rounds, 28, 0, find_zero_u64),
        "find_zero_u64_first_51" => scan1_u64(rounds, 51, 0, find_zero_u64),
        "find_zero_u64_first_999" => scan1_u64(rounds, 999, 0, find_zero_u64),
        "find_zero_u64_middle_10" => scan1_u64(rounds, 10, 5, find_zero_u64),
        "find_zero_u64_middle_16" => scan1_u64(rounds, 16, 8, find_zero_u64),
        "find_zero_u64_middle_256" => scan1_u64(rounds, 256, 128, find_zero_u64),
        "find_zero_u64_middle_28" => scan1_u64(rounds, 28, 14, find_zero_u64),
        "find_zero_u64_middle_51" => scan1_u64(rounds, 51, 25, find_zero_u64),
        "find_zero_u64_middle_999" => scan1_u64(rounds, 999, 499, find_zero_u64),
        "find_zero_u64_none_10" => scan1_u64(rounds, 10, 10, find_zero_u64),
        "find_zero_u64_none_16" => scan1_u64(rounds, 16, 16, find_zero_u64),
        "find_zero_u64_none_256" => scan1_u64(rounds, 256, 256, find_zero_u64),
        "find_zero_u64_none_28" => scan1_u64(rounds, 28, 28, find_zero_u64),
        "find_zero_u64_none_51" => scan1_u64(rounds, 51, 51, find_zero_u64),
        "find_zero_u64_none_999" => scan1_u64(rounds, 999, 999, find_zero_u64),
        "find_zero_u8_first_10" => scan1_u8(rounds, 10, 0, find_zero_u8),
        "find_zero_u8_first_16" => scan1_u8(rounds, 16, 0, find_zero_u8),
        "find_zero_u8_first_256" => scan1_u8(rounds, 256, 0, find_zero_u8),
        "find_zero_u8_first_28" => scan1_u8(rounds, 28, 0, find_zero_u8),
        "find_zero_u8_first_51" => scan1_u8(rounds, 51, 0, find_zero_u8),
        "find_zero_u8_first_999" => scan1_u8(rounds, 999, 0, find_zero_u8),
        "find_zero_u8_middle_10" => scan1_u8(rounds, 10, 5, find_zero_u8),
        "find_zero_u8_middle_16" => scan1_u8(rounds, 16, 8, find_zero_u8),
        "find_zero_u8_middle_256" => scan1_u8(rounds, 256, 128, find_zero_u8),
        "find_zero_u8_middle_28" => scan1_u8(rounds, 28, 14, find_zero_u8),
        "find_zero_u8_middle_51" => scan1_u8(rounds, 51, 25, find_zero_u8),
        "find_zero_u8_middle_999" => scan1_u8(rounds, 999, 499, find_zero_u8),
        "find_zero_u8_none_10" => scan1_u8(rounds, 10, 10, find_zero_u8),
        "find_zero_u8_none_16" => scan1_u8(rounds, 16, 16, find_zero_u8),
        "find_zero_u8_none_256" => scan1_u8(rounds, 256, 256, find_zero_u8),
        "find_zero_u8_none_28" => scan1_u8(rounds, 28, 28, find_zero_u8),
        "find_zero_u8_none_51" => scan1_u8(rounds, 51, 51, find_zero_u8),
        "find_zero_u8_none_999" => scan1_u8(rounds, 999, 999, find_zero_u8),
        "first_mismatch_u16_first_10" => scan2_u16(rounds, 10, 0, first_mismatch_u16),
        "first_mismatch_u16_first_16" => scan2_u16(rounds, 16, 0, first_mismatch_u16),
        "first_mismatch_u16_first_256" => scan2_u16(rounds, 256, 0, first_mismatch_u16),
        "first_mismatch_u16_first_28" => scan2_u16(rounds, 28, 0, first_mismatch_u16),
        "first_mismatch_u16_first_51" => scan2_u16(rounds, 51, 0, first_mismatch_u16),
        "first_mismatch_u16_first_999" => scan2_u16(rounds, 999, 0, first_mismatch_u16),
        "first_mismatch_u16_middle_10" => scan2_u16(rounds, 10, 5, first_mismatch_u16),
        "first_mismatch_u16_middle_16" => scan2_u16(rounds, 16, 8, first_mismatch_u16),
        "first_mismatch_u16_middle_256" => scan2_u16(rounds, 256, 128, first_mismatch_u16),
        "first_mismatch_u16_middle_28" => scan2_u16(rounds, 28, 14, first_mismatch_u16),
        "first_mismatch_u16_middle_51" => scan2_u16(rounds, 51, 25, first_mismatch_u16),
        "first_mismatch_u16_middle_999" => scan2_u16(rounds, 999, 499, first_mismatch_u16),
        "first_mismatch_u16_none_10" => scan2_u16(rounds, 10, 10, first_mismatch_u16),
        "first_mismatch_u16_none_16" => scan2_u16(rounds, 16, 16, first_mismatch_u16),
        "first_mismatch_u16_none_256" => scan2_u16(rounds, 256, 256, first_mismatch_u16),
        "first_mismatch_u16_none_28" => scan2_u16(rounds, 28, 28, first_mismatch_u16),
        "first_mismatch_u16_none_51" => scan2_u16(rounds, 51, 51, first_mismatch_u16),
        "first_mismatch_u16_none_999" => scan2_u16(rounds, 999, 999, first_mismatch_u16),
        "first_mismatch_u32_first_10" => scan2_u32(rounds, 10, 0, first_mismatch_u32),
        "first_mismatch_u32_first_16" => scan2_u32(rounds, 16, 0, first_mismatch_u32),
        "first_mismatch_u32_first_256" => scan2_u32(rounds, 256, 0, first_mismatch_u32),
        "first_mismatch_u32_first_28" => scan2_u32(rounds, 28, 0, first_mismatch_u32),
        "first_mismatch_u32_first_51" => scan2_u32(rounds, 51, 0, first_mismatch_u32),
        "first_mismatch_u32_first_999" => scan2_u32(rounds, 999, 0, first_mismatch_u32),
        "first_mismatch_u32_middle_10" => scan2_u32(rounds, 10, 5, first_mismatch_u32),
        "first_mismatch_u32_middle_16" => scan2_u32(rounds, 16, 8, first_mismatch_u32),
        "first_mismatch_u32_middle_256" => scan2_u32(rounds, 256, 128, first_mismatch_u32),
        "first_mismatch_u32_middle_28" => scan2_u32(rounds, 28, 14, first_mismatch_u32),
        "first_mismatch_u32_middle_51" => scan2_u32(rounds, 51, 25, first_mismatch_u32),
        "first_mismatch_u32_middle_999" => scan2_u32(rounds, 999, 499, first_mismatch_u32),
        "first_mismatch_u32_none_10" => scan2_u32(rounds, 10, 10, first_mismatch_u32),
        "first_mismatch_u32_none_16" => scan2_u32(rounds, 16, 16, first_mismatch_u32),
        "first_mismatch_u32_none_256" => scan2_u32(rounds, 256, 256, first_mismatch_u32),
        "first_mismatch_u32_none_28" => scan2_u32(rounds, 28, 28, first_mismatch_u32),
        "first_mismatch_u32_none_51" => scan2_u32(rounds, 51, 51, first_mismatch_u32),
        "first_mismatch_u32_none_999" => scan2_u32(rounds, 999, 999, first_mismatch_u32),
        "first_mismatch_u64_first_10" => scan2_u64(rounds, 10, 0, first_mismatch_u64),
        "first_mismatch_u64_first_16" => scan2_u64(rounds, 16, 0, first_mismatch_u64),
        "first_mismatch_u64_first_256" => scan2_u64(rounds, 256, 0, first_mismatch_u64),
        "first_mismatch_u64_first_28" => scan2_u64(rounds, 28, 0, first_mismatch_u64),
        "first_mismatch_u64_first_51" => scan2_u64(rounds, 51, 0, first_mismatch_u64),
        "first_mismatch_u64_first_999" => scan2_u64(rounds, 999, 0, first_mismatch_u64),
        "first_mismatch_u64_middle_10" => scan2_u64(rounds, 10, 5, first_mismatch_u64),
        "first_mismatch_u64_middle_16" => scan2_u64(rounds, 16, 8, first_mismatch_u64),
        "first_mismatch_u64_middle_256" => scan2_u64(rounds, 256, 128, first_mismatch_u64),
        "first_mismatch_u64_middle_28" => scan2_u64(rounds, 28, 14, first_mismatch_u64),
        "first_mismatch_u64_middle_51" => scan2_u64(rounds, 51, 25, first_mismatch_u64),
        "first_mismatch_u64_middle_999" => scan2_u64(rounds, 999, 499, first_mismatch_u64),
        "first_mismatch_u64_none_10" => scan2_u64(rounds, 10, 10, first_mismatch_u64),
        "first_mismatch_u64_none_16" => scan2_u64(rounds, 16, 16, first_mismatch_u64),
        "first_mismatch_u64_none_256" => scan2_u64(rounds, 256, 256, first_mismatch_u64),
        "first_mismatch_u64_none_28" => scan2_u64(rounds, 28, 28, first_mismatch_u64),
        "first_mismatch_u64_none_51" => scan2_u64(rounds, 51, 51, first_mismatch_u64),
        "first_mismatch_u64_none_999" => scan2_u64(rounds, 999, 999, first_mismatch_u64),
        "first_mismatch_u8_first_10" => scan2_u8(rounds, 10, 0, first_mismatch_u8),
        "first_mismatch_u8_first_16" => scan2_u8(rounds, 16, 0, first_mismatch_u8),
        "first_mismatch_u8_first_256" => scan2_u8(rounds, 256, 0, first_mismatch_u8),
        "first_mismatch_u8_first_28" => scan2_u8(rounds, 28, 0, first_mismatch_u8),
        "first_mismatch_u8_first_51" => scan2_u8(rounds, 51, 0, first_mismatch_u8),
        "first_mismatch_u8_first_999" => scan2_u8(rounds, 999, 0, first_mismatch_u8),
        "first_mismatch_u8_middle_10" => scan2_u8(rounds, 10, 5, first_mismatch_u8),
        "first_mismatch_u8_middle_16" => scan2_u8(rounds, 16, 8, first_mismatch_u8),
        "first_mismatch_u8_middle_256" => scan2_u8(rounds, 256, 128, first_mismatch_u8),
        "first_mismatch_u8_middle_28" => scan2_u8(rounds, 28, 14, first_mismatch_u8),
        "first_mismatch_u8_middle_51" => scan2_u8(rounds, 51, 25, first_mismatch_u8),
        "first_mismatch_u8_middle_999" => scan2_u8(rounds, 999, 499, first_mismatch_u8),
        "first_mismatch_u8_none_10" => scan2_u8(rounds, 10, 10, first_mismatch_u8),
        "first_mismatch_u8_none_16" => scan2_u8(rounds, 16, 16, first_mismatch_u8),
        "first_mismatch_u8_none_256" => scan2_u8(rounds, 256, 256, first_mismatch_u8),
        "first_mismatch_u8_none_28" => scan2_u8(rounds, 28, 28, first_mismatch_u8),
        "first_mismatch_u8_none_51" => scan2_u8(rounds, 51, 51, first_mismatch_u8),
        "first_mismatch_u8_none_999" => scan2_u8(rounds, 999, 999, first_mismatch_u8),
        "first_unit_product_u16_first_10" => scan3_u16(rounds, 10, 0, first_unit_product_u16),
        "first_unit_product_u16_first_16" => scan3_u16(rounds, 16, 0, first_unit_product_u16),
        "first_unit_product_u16_first_256" => scan3_u16(rounds, 256, 0, first_unit_product_u16),
        "first_unit_product_u16_first_28" => scan3_u16(rounds, 28, 0, first_unit_product_u16),
        "first_unit_product_u16_first_51" => scan3_u16(rounds, 51, 0, first_unit_product_u16),
        "first_unit_product_u16_first_999" => scan3_u16(rounds, 999, 0, first_unit_product_u16),
        "first_unit_product_u16_middle_10" => scan3_u16(rounds, 10, 5, first_unit_product_u16),
        "first_unit_product_u16_middle_16" => scan3_u16(rounds, 16, 8, first_unit_product_u16),
        "first_unit_product_u16_middle_256" => scan3_u16(rounds, 256, 128, first_unit_product_u16),
        "first_unit_product_u16_middle_28" => scan3_u16(rounds, 28, 14, first_unit_product_u16),
        "first_unit_product_u16_middle_51" => scan3_u16(rounds, 51, 25, first_unit_product_u16),
        "first_unit_product_u16_middle_999" => scan3_u16(rounds, 999, 499, first_unit_product_u16),
        "first_unit_product_u16_none_10" => scan3_u16(rounds, 10, 10, first_unit_product_u16),
        "first_unit_product_u16_none_16" => scan3_u16(rounds, 16, 16, first_unit_product_u16),
        "first_unit_product_u16_none_256" => scan3_u16(rounds, 256, 256, first_unit_product_u16),
        "first_unit_product_u16_none_28" => scan3_u16(rounds, 28, 28, first_unit_product_u16),
        "first_unit_product_u16_none_51" => scan3_u16(rounds, 51, 51, first_unit_product_u16),
        "first_unit_product_u16_none_999" => scan3_u16(rounds, 999, 999, first_unit_product_u16),
        "first_unit_product_u32_first_10" => scan3_u32(rounds, 10, 0, first_unit_product_u32),
        "first_unit_product_u32_first_16" => scan3_u32(rounds, 16, 0, first_unit_product_u32),
        "first_unit_product_u32_first_256" => scan3_u32(rounds, 256, 0, first_unit_product_u32),
        "first_unit_product_u32_first_28" => scan3_u32(rounds, 28, 0, first_unit_product_u32),
        "first_unit_product_u32_first_51" => scan3_u32(rounds, 51, 0, first_unit_product_u32),
        "first_unit_product_u32_first_999" => scan3_u32(rounds, 999, 0, first_unit_product_u32),
        "first_unit_product_u32_middle_10" => scan3_u32(rounds, 10, 5, first_unit_product_u32),
        "first_unit_product_u32_middle_16" => scan3_u32(rounds, 16, 8, first_unit_product_u32),
        "first_unit_product_u32_middle_256" => scan3_u32(rounds, 256, 128, first_unit_product_u32),
        "first_unit_product_u32_middle_28" => scan3_u32(rounds, 28, 14, first_unit_product_u32),
        "first_unit_product_u32_middle_51" => scan3_u32(rounds, 51, 25, first_unit_product_u32),
        "first_unit_product_u32_middle_999" => scan3_u32(rounds, 999, 499, first_unit_product_u32),
        "first_unit_product_u32_none_10" => scan3_u32(rounds, 10, 10, first_unit_product_u32),
        "first_unit_product_u32_none_16" => scan3_u32(rounds, 16, 16, first_unit_product_u32),
        "first_unit_product_u32_none_256" => scan3_u32(rounds, 256, 256, first_unit_product_u32),
        "first_unit_product_u32_none_28" => scan3_u32(rounds, 28, 28, first_unit_product_u32),
        "first_unit_product_u32_none_51" => scan3_u32(rounds, 51, 51, first_unit_product_u32),
        "first_unit_product_u32_none_999" => scan3_u32(rounds, 999, 999, first_unit_product_u32),
        "first_unit_product_u64_first_10" => scan3_u64(rounds, 10, 0, first_unit_product_u64),
        "first_unit_product_u64_first_16" => scan3_u64(rounds, 16, 0, first_unit_product_u64),
        "first_unit_product_u64_first_256" => scan3_u64(rounds, 256, 0, first_unit_product_u64),
        "first_unit_product_u64_first_28" => scan3_u64(rounds, 28, 0, first_unit_product_u64),
        "first_unit_product_u64_first_51" => scan3_u64(rounds, 51, 0, first_unit_product_u64),
        "first_unit_product_u64_first_999" => scan3_u64(rounds, 999, 0, first_unit_product_u64),
        "first_unit_product_u64_middle_10" => scan3_u64(rounds, 10, 5, first_unit_product_u64),
        "first_unit_product_u64_middle_16" => scan3_u64(rounds, 16, 8, first_unit_product_u64),
        "first_unit_product_u64_middle_256" => scan3_u64(rounds, 256, 128, first_unit_product_u64),
        "first_unit_product_u64_middle_28" => scan3_u64(rounds, 28, 14, first_unit_product_u64),
        "first_unit_product_u64_middle_51" => scan3_u64(rounds, 51, 25, first_unit_product_u64),
        "first_unit_product_u64_middle_999" => scan3_u64(rounds, 999, 499, first_unit_product_u64),
        "first_unit_product_u64_none_10" => scan3_u64(rounds, 10, 10, first_unit_product_u64),
        "first_unit_product_u64_none_16" => scan3_u64(rounds, 16, 16, first_unit_product_u64),
        "first_unit_product_u64_none_256" => scan3_u64(rounds, 256, 256, first_unit_product_u64),
        "first_unit_product_u64_none_28" => scan3_u64(rounds, 28, 28, first_unit_product_u64),
        "first_unit_product_u64_none_51" => scan3_u64(rounds, 51, 51, first_unit_product_u64),
        "first_unit_product_u64_none_999" => scan3_u64(rounds, 999, 999, first_unit_product_u64),
        "first_unit_product_u8_first_10" => scan3_u8(rounds, 10, 0, first_unit_product_u8),
        "first_unit_product_u8_first_16" => scan3_u8(rounds, 16, 0, first_unit_product_u8),
        "first_unit_product_u8_first_256" => scan3_u8(rounds, 256, 0, first_unit_product_u8),
        "first_unit_product_u8_first_28" => scan3_u8(rounds, 28, 0, first_unit_product_u8),
        "first_unit_product_u8_first_51" => scan3_u8(rounds, 51, 0, first_unit_product_u8),
        "first_unit_product_u8_first_999" => scan3_u8(rounds, 999, 0, first_unit_product_u8),
        "first_unit_product_u8_middle_10" => scan3_u8(rounds, 10, 5, first_unit_product_u8),
        "first_unit_product_u8_middle_16" => scan3_u8(rounds, 16, 8, first_unit_product_u8),
        "first_unit_product_u8_middle_256" => scan3_u8(rounds, 256, 128, first_unit_product_u8),
        "first_unit_product_u8_middle_28" => scan3_u8(rounds, 28, 14, first_unit_product_u8),
        "first_unit_product_u8_middle_51" => scan3_u8(rounds, 51, 25, first_unit_product_u8),
        "first_unit_product_u8_middle_999" => scan3_u8(rounds, 999, 499, first_unit_product_u8),
        "first_unit_product_u8_none_10" => scan3_u8(rounds, 10, 10, first_unit_product_u8),
        "first_unit_product_u8_none_16" => scan3_u8(rounds, 16, 16, first_unit_product_u8),
        "first_unit_product_u8_none_256" => scan3_u8(rounds, 256, 256, first_unit_product_u8),
        "first_unit_product_u8_none_28" => scan3_u8(rounds, 28, 28, first_unit_product_u8),
        "first_unit_product_u8_none_51" => scan3_u8(rounds, 51, 51, first_unit_product_u8),
        "first_unit_product_u8_none_999" => scan3_u8(rounds, 999, 999, first_unit_product_u8),
        "gaussian_mean" => time_gaussian_mean(rounds),
        "increment_3_u16" => time_increment_3_u16(rounds),
        "increment_3_u32" => time_increment_3_u32(rounds),
        "increment_3_u64" => time_increment_3_u64(rounds),
        "increment_3_u8" => time_increment_3_u8(rounds),
        "increment_5_u16" => time_increment_5_u16(rounds),
        "increment_5_u32" => time_increment_5_u32(rounds),
        "increment_5_u64" => time_increment_5_u64(rounds),
        "increment_5_u8" => time_increment_5_u8(rounds),
        "interleave_add_1_8" => time_interleave_add(rounds, 1, 9, 36),
        "interleave_add_33_64" => time_interleave_add(rounds, 33, 65, 1552),
        "interleave_add_65_128" => time_interleave_add(rounds, 65, 129, 6176),
        "interleave_add_9_32" => time_interleave_add(rounds, 9, 33, 492),
        "interleave_mixed_add_1_8" => time_interleave_mixed_add(rounds, 1, 9, 36),
        "interleave_mixed_add_33_64" => time_interleave_mixed_add(rounds, 33, 65, 1552),
        "interleave_mixed_add_65_128" => time_interleave_mixed_add(rounds, 65, 129, 6176),
        "interleave_mixed_add_9_32" => time_interleave_mixed_add(rounds, 9, 33, 492),
        "interleave_mixed_total_1_8" => time_interleave_mixed_total(rounds, 1, 9, 36),
        "interleave_mixed_total_33_64" => time_interleave_mixed_total(rounds, 33, 65, 1552),
        "interleave_mixed_total_65_128" => time_interleave_mixed_total(rounds, 65, 129, 6176),
        "interleave_mixed_total_9_32" => time_interleave_mixed_total(rounds, 9, 33, 492),
        "interleave_total_1_8" => time_interleave_total(rounds, 1, 9, 36),
        "interleave_total_33_64" => time_interleave_total(rounds, 33, 65, 1552),
        "interleave_total_65_128" => time_interleave_total(rounds, 65, 129, 6176),
        "interleave_total_9_32" => time_interleave_total(rounds, 9, 33, 492),
        "interpolate_cubic" => time_interpolate_cubic(rounds),
        "interpolate_linear" => time_interpolate_linear(rounds),
        "lag_sum_1" => time_lag_sum_1(rounds),
        "lag_sum_2" => time_lag_sum_2(rounds),
        "lag_sum_3" => time_lag_sum_3(rounds),
        "lanes16_abs_f32" => lanes_f32_to_f32(rounds, 8192, lanes16_abs_f32),
        "lanes16_add_f32_f32" => lanes_f32_f32_to_f32(rounds, 8192, lanes16_add_f32_f32),
        "lanes16_ceil_f32" => lanes_f32_to_f32(rounds, 8192, lanes16_ceil_f32),
        "lanes16_count_ones_u16" => lanes_u16_to_u16(rounds, 8192, lanes16_count_ones_u16),
        "lanes16_count_ones_u8" => lanes_u8_to_u8(rounds, 8192, lanes16_count_ones_u8),
        "lanes16_div_f32_f32" => lanes_f32_f32_to_f32(rounds, 8192, lanes16_div_f32_f32),
        "lanes16_floor_f32" => lanes_f32_to_f32(rounds, 8192, lanes16_floor_f32),
        "lanes16_leading_zeros_u16" => lanes_u16_to_u16(rounds, 8192, lanes16_leading_zeros_u16),
        "lanes16_leading_zeros_u8" => lanes_u8_to_u8(rounds, 8192, lanes16_leading_zeros_u8),
        "lanes16_mul_f32_f32" => lanes_f32_f32_to_f32(rounds, 8192, lanes16_mul_f32_f32),
        "lanes16_reverse_bits_u16" => lanes_u16_to_u16(rounds, 8192, lanes16_reverse_bits_u16),
        "lanes16_reverse_bits_u8" => lanes_u8_to_u8(rounds, 8192, lanes16_reverse_bits_u8),
        "lanes16_round_even_f32" => lanes_f32_to_f32(rounds, 8192, lanes16_round_even_f32),
        "lanes16_sitofp_i16_to_f32" => lanes_i16_to_f32(rounds, 8192, lanes16_sitofp_i16_to_f32),
        "lanes16_sitofp_i32_to_f32" => lanes_i32_to_f32(rounds, 8192, lanes16_sitofp_i32_to_f32),
        "lanes16_sitofp_i8_to_f32" => lanes_i8_to_f32(rounds, 8192, lanes16_sitofp_i8_to_f32),
        "lanes16_sqrt_f32" => lanes_f32_to_f32(rounds, 8192, lanes16_sqrt_f32),
        "lanes16_sub_f32_f32" => lanes_f32_f32_to_f32(rounds, 8192, lanes16_sub_f32_f32),
        "lanes16_swap_bytes_u16" => lanes_u16_to_u16(rounds, 8192, lanes16_swap_bytes_u16),
        "lanes16_trailing_zeros_u16" => lanes_u16_to_u16(rounds, 8192, lanes16_trailing_zeros_u16),
        "lanes16_trailing_zeros_u8" => lanes_u8_to_u8(rounds, 8192, lanes16_trailing_zeros_u8),
        "lanes16_trunc_f32" => lanes_f32_to_f32(rounds, 8192, lanes16_trunc_f32),
        "lanes16_uitofp_u16_to_f32" => lanes_u16_to_f32(rounds, 8192, lanes16_uitofp_u16_to_f32),
        "lanes16_uitofp_u32_to_f32" => lanes_u32_to_f32(rounds, 8192, lanes16_uitofp_u32_to_f32),
        "lanes16_uitofp_u8_to_f32" => lanes_u8_to_f32(rounds, 8192, lanes16_uitofp_u8_to_f32),
        "lanes2_abs_f64" => lanes_f64_to_f64(rounds, 8192, lanes2_abs_f64),
        "lanes2_add_f64_f64" => lanes_f64_f64_to_f64(rounds, 8192, lanes2_add_f64_f64),
        "lanes2_ceil_f64" => lanes_f64_to_f64(rounds, 8192, lanes2_ceil_f64),
        "lanes2_count_ones_u64" => lanes_u64_to_u64(rounds, 8192, lanes2_count_ones_u64),
        "lanes2_div_f64_f64" => lanes_f64_f64_to_f64(rounds, 8192, lanes2_div_f64_f64),
        "lanes2_floor_f64" => lanes_f64_to_f64(rounds, 8192, lanes2_floor_f64),
        "lanes2_leading_zeros_u64" => lanes_u64_to_u64(rounds, 8192, lanes2_leading_zeros_u64),
        "lanes2_mul_f64_f64" => lanes_f64_f64_to_f64(rounds, 8192, lanes2_mul_f64_f64),
        "lanes2_reverse_bits_u64" => lanes_u64_to_u64(rounds, 8192, lanes2_reverse_bits_u64),
        "lanes2_round_even_f64" => lanes_f64_to_f64(rounds, 8192, lanes2_round_even_f64),
        "lanes2_sitofp_i16_to_f64" => lanes_i16_to_f64(rounds, 8192, lanes2_sitofp_i16_to_f64),
        "lanes2_sitofp_i32_to_f64" => lanes_i32_to_f64(rounds, 8192, lanes2_sitofp_i32_to_f64),
        "lanes2_sitofp_i64_to_f32" => lanes_i64_to_f32(rounds, 8192, lanes2_sitofp_i64_to_f32),
        "lanes2_sitofp_i64_to_f64" => lanes_i64_to_f64(rounds, 8192, lanes2_sitofp_i64_to_f64),
        "lanes2_sitofp_i8_to_f64" => lanes_i8_to_f64(rounds, 8192, lanes2_sitofp_i8_to_f64),
        "lanes2_sqrt_f64" => lanes_f64_to_f64(rounds, 8192, lanes2_sqrt_f64),
        "lanes2_sub_f64_f64" => lanes_f64_f64_to_f64(rounds, 8192, lanes2_sub_f64_f64),
        "lanes2_swap_bytes_u64" => lanes_u64_to_u64(rounds, 8192, lanes2_swap_bytes_u64),
        "lanes2_trailing_zeros_u64" => lanes_u64_to_u64(rounds, 8192, lanes2_trailing_zeros_u64),
        "lanes2_trunc_f64" => lanes_f64_to_f64(rounds, 8192, lanes2_trunc_f64),
        "lanes2_uitofp_divide_u64_to_f32" => {
            lanes_u64_to_f32(rounds, 8192, lanes2_uitofp_divide_u64_to_f32)
        }
        "lanes2_uitofp_u16_to_f64" => lanes_u16_to_f64(rounds, 8192, lanes2_uitofp_u16_to_f64),
        "lanes2_uitofp_u32_to_f64" => lanes_u32_to_f64(rounds, 8192, lanes2_uitofp_u32_to_f64),
        "lanes2_uitofp_u64_to_f32" => lanes_u64_to_f32(rounds, 8192, lanes2_uitofp_u64_to_f32),
        "lanes2_uitofp_u64_to_f64" => lanes_u64_to_f64(rounds, 8192, lanes2_uitofp_u64_to_f64),
        "lanes2_uitofp_u8_to_f64" => lanes_u8_to_f64(rounds, 8192, lanes2_uitofp_u8_to_f64),
        "lanes32_count_ones_u8" => lanes_u8_to_u8(rounds, 8192, lanes32_count_ones_u8),
        "lanes32_leading_zeros_u8" => lanes_u8_to_u8(rounds, 8192, lanes32_leading_zeros_u8),
        "lanes32_reverse_bits_u8" => lanes_u8_to_u8(rounds, 8192, lanes32_reverse_bits_u8),
        "lanes32_trailing_zeros_u8" => lanes_u8_to_u8(rounds, 8192, lanes32_trailing_zeros_u8),
        "lanes4_abs_f64" => lanes_f64_to_f64(rounds, 8192, lanes4_abs_f64),
        "lanes4_add_f32_f32" => lanes_f32_f32_to_f32(rounds, 8192, lanes4_add_f32_f32),
        "lanes4_add_f64_f64" => lanes_f64_f64_to_f64(rounds, 8192, lanes4_add_f64_f64),
        "lanes4_ceil_f64" => lanes_f64_to_f64(rounds, 8192, lanes4_ceil_f64),
        "lanes4_count_ones_u32" => lanes_u32_to_u32(rounds, 8192, lanes4_count_ones_u32),
        "lanes4_count_ones_u64" => lanes_u64_to_u64(rounds, 8192, lanes4_count_ones_u64),
        "lanes4_div_f32_f32" => lanes_f32_f32_to_f32(rounds, 8192, lanes4_div_f32_f32),
        "lanes4_div_f64_f64" => lanes_f64_f64_to_f64(rounds, 8192, lanes4_div_f64_f64),
        "lanes4_divide_i32_i32" => lanes_i32_i32_to_i32(rounds, 8192, lanes4_divide_i32_i32),
        "lanes4_divide_u32_u32" => lanes_u32_u32_to_u32(rounds, 8192, lanes4_divide_u32_u32),
        "lanes4_floor_f64" => lanes_f64_to_f64(rounds, 8192, lanes4_floor_f64),
        "lanes4_fptosi_f32_to_i32" => lanes_f32_to_i32(rounds, 8192, lanes4_fptosi_f32_to_i32),
        "lanes4_fptosi_f64_to_i32" => lanes_f64_to_i32(rounds, 8192, lanes4_fptosi_f64_to_i32),
        "lanes4_leading_zeros_u32" => lanes_u32_to_u32(rounds, 8192, lanes4_leading_zeros_u32),
        "lanes4_leading_zeros_u64" => lanes_u64_to_u64(rounds, 8192, lanes4_leading_zeros_u64),
        "lanes4_mul_f32_f32" => lanes_f32_f32_to_f32(rounds, 8192, lanes4_mul_f32_f32),
        "lanes4_mul_f64_f64" => lanes_f64_f64_to_f64(rounds, 8192, lanes4_mul_f64_f64),
        "lanes4_reverse_bits_u32" => lanes_u32_to_u32(rounds, 8192, lanes4_reverse_bits_u32),
        "lanes4_reverse_bits_u64" => lanes_u64_to_u64(rounds, 8192, lanes4_reverse_bits_u64),
        "lanes4_round_even_f32" => lanes_f32_to_f32(rounds, 8192, lanes4_round_even_f32),
        "lanes4_round_even_f64" => lanes_f64_to_f64(rounds, 8192, lanes4_round_even_f64),
        "lanes4_sitofp_i16_to_f32" => lanes_i16_to_f32(rounds, 8192, lanes4_sitofp_i16_to_f32),
        "lanes4_sitofp_i16_to_f64" => lanes_i16_to_f64(rounds, 8192, lanes4_sitofp_i16_to_f64),
        "lanes4_sitofp_i32_to_f32" => lanes_i32_to_f32(rounds, 8192, lanes4_sitofp_i32_to_f32),
        "lanes4_sitofp_i32_to_f64" => lanes_i32_to_f64(rounds, 8192, lanes4_sitofp_i32_to_f64),
        "lanes4_sitofp_i64_to_f32" => lanes_i64_to_f32(rounds, 8192, lanes4_sitofp_i64_to_f32),
        "lanes4_sitofp_i64_to_f64" => lanes_i64_to_f64(rounds, 8192, lanes4_sitofp_i64_to_f64),
        "lanes4_sitofp_i8_to_f32" => lanes_i8_to_f32(rounds, 8192, lanes4_sitofp_i8_to_f32),
        "lanes4_sitofp_i8_to_f64" => lanes_i8_to_f64(rounds, 8192, lanes4_sitofp_i8_to_f64),
        "lanes4_sitofp_with_const_i32_to_f64" => {
            lanes_i32_to_f64(rounds, 8192, lanes4_sitofp_with_const_i32_to_f64)
        }
        "lanes4_sitofp_with_zeroinitializer_i32_to_f64" => {
            lanes_i32_to_f64(rounds, 8192, lanes4_sitofp_with_zeroinitializer_i32_to_f64)
        }
        "lanes4_sqrt_f64" => lanes_f64_to_f64(rounds, 8192, lanes4_sqrt_f64),
        "lanes4_sub_f32_f32" => lanes_f32_f32_to_f32(rounds, 8192, lanes4_sub_f32_f32),
        "lanes4_sub_f64_f64" => lanes_f64_f64_to_f64(rounds, 8192, lanes4_sub_f64_f64),
        "lanes4_swap_bytes_u32" => lanes_u32_to_u32(rounds, 8192, lanes4_swap_bytes_u32),
        "lanes4_swap_bytes_u64" => lanes_u64_to_u64(rounds, 8192, lanes4_swap_bytes_u64),
        "lanes4_trailing_zeros_u32" => lanes_u32_to_u32(rounds, 8192, lanes4_trailing_zeros_u32),
        "lanes4_trailing_zeros_u64" => lanes_u64_to_u64(rounds, 8192, lanes4_trailing_zeros_u64),
        "lanes4_trunc_f32" => lanes_f32_to_f32(rounds, 8192, lanes4_trunc_f32),
        "lanes4_trunc_f64" => lanes_f64_to_f64(rounds, 8192, lanes4_trunc_f64),
        "lanes4_uitofp_u16_to_f32" => lanes_u16_to_f32(rounds, 8192, lanes4_uitofp_u16_to_f32),
        "lanes4_uitofp_u16_to_f64" => lanes_u16_to_f64(rounds, 8192, lanes4_uitofp_u16_to_f64),
        "lanes4_uitofp_u32_to_f32" => lanes_u32_to_f32(rounds, 8192, lanes4_uitofp_u32_to_f32),
        "lanes4_uitofp_u32_to_f64" => lanes_u32_to_f64(rounds, 8192, lanes4_uitofp_u32_to_f64),
        "lanes4_uitofp_u64_to_f32" => lanes_u64_to_f32(rounds, 8192, lanes4_uitofp_u64_to_f32),
        "lanes4_uitofp_u64_to_f64" => lanes_u64_to_f64(rounds, 8192, lanes4_uitofp_u64_to_f64),
        "lanes4_uitofp_u8_to_f32" => lanes_u8_to_f32(rounds, 8192, lanes4_uitofp_u8_to_f32),
        "lanes4_uitofp_u8_to_f64" => lanes_u8_to_f64(rounds, 8192, lanes4_uitofp_u8_to_f64),
        "lanes8_abs_f32" => lanes_f32_to_f32(rounds, 8192, lanes8_abs_f32),
        "lanes8_abs_f64" => lanes_f64_to_f64(rounds, 8192, lanes8_abs_f64),
        "lanes8_add_f32_f32" => lanes_f32_f32_to_f32(rounds, 8192, lanes8_add_f32_f32),
        "lanes8_add_f64_f64" => lanes_f64_f64_to_f64(rounds, 8192, lanes8_add_f64_f64),
        "lanes8_ceil_f32" => lanes_f32_to_f32(rounds, 8192, lanes8_ceil_f32),
        "lanes8_ceil_f64" => lanes_f64_to_f64(rounds, 8192, lanes8_ceil_f64),
        "lanes8_count_ones_u16" => lanes_u16_to_u16(rounds, 8192, lanes8_count_ones_u16),
        "lanes8_count_ones_u32" => lanes_u32_to_u32(rounds, 8192, lanes8_count_ones_u32),
        "lanes8_div_f32_f32" => lanes_f32_f32_to_f32(rounds, 8192, lanes8_div_f32_f32),
        "lanes8_div_f64_f64" => lanes_f64_f64_to_f64(rounds, 8192, lanes8_div_f64_f64),
        "lanes8_floor_f32" => lanes_f32_to_f32(rounds, 8192, lanes8_floor_f32),
        "lanes8_floor_f64" => lanes_f64_to_f64(rounds, 8192, lanes8_floor_f64),
        "lanes8_fptosi_f32_to_i16" => lanes_f32_to_i16(rounds, 8192, lanes8_fptosi_f32_to_i16),
        "lanes8_fptosi_f32_to_i32" => lanes_f32_to_i32(rounds, 8192, lanes8_fptosi_f32_to_i32),
        "lanes8_fptosi_f32_to_i64" => lanes_f32_to_i64(rounds, 8192, lanes8_fptosi_f32_to_i64),
        "lanes8_fptosi_f32_to_i8" => lanes_f32_to_i8(rounds, 8192, lanes8_fptosi_f32_to_i8),
        "lanes8_fptosi_f64_to_i16" => lanes_f64_to_i16(rounds, 8192, lanes8_fptosi_f64_to_i16),
        "lanes8_fptosi_f64_to_i32" => lanes_f64_to_i32(rounds, 8192, lanes8_fptosi_f64_to_i32),
        "lanes8_fptosi_f64_to_i64" => lanes_f64_to_i64(rounds, 8192, lanes8_fptosi_f64_to_i64),
        "lanes8_fptosi_f64_to_i8" => lanes_f64_to_i8(rounds, 8192, lanes8_fptosi_f64_to_i8),
        "lanes8_fptoui_f32_to_u16" => lanes_f32_to_u16(rounds, 8192, lanes8_fptoui_f32_to_u16),
        "lanes8_fptoui_f32_to_u32" => lanes_f32_to_u32(rounds, 8192, lanes8_fptoui_f32_to_u32),
        "lanes8_fptoui_f32_to_u64" => lanes_f32_to_u64(rounds, 8192, lanes8_fptoui_f32_to_u64),
        "lanes8_fptoui_f32_to_u8" => lanes_f32_to_u8(rounds, 8192, lanes8_fptoui_f32_to_u8),
        "lanes8_fptoui_f64_to_u16" => lanes_f64_to_u16(rounds, 8192, lanes8_fptoui_f64_to_u16),
        "lanes8_fptoui_f64_to_u32" => lanes_f64_to_u32(rounds, 8192, lanes8_fptoui_f64_to_u32),
        "lanes8_fptoui_f64_to_u64" => lanes_f64_to_u64(rounds, 8192, lanes8_fptoui_f64_to_u64),
        "lanes8_fptoui_f64_to_u8" => lanes_f64_to_u8(rounds, 8192, lanes8_fptoui_f64_to_u8),
        "lanes8_leading_zeros_u16" => lanes_u16_to_u16(rounds, 8192, lanes8_leading_zeros_u16),
        "lanes8_leading_zeros_u32" => lanes_u32_to_u32(rounds, 8192, lanes8_leading_zeros_u32),
        "lanes8_mul_f32_f32" => lanes_f32_f32_to_f32(rounds, 8192, lanes8_mul_f32_f32),
        "lanes8_mul_f64_f64" => lanes_f64_f64_to_f64(rounds, 8192, lanes8_mul_f64_f64),
        "lanes8_reverse_bits_u16" => lanes_u16_to_u16(rounds, 8192, lanes8_reverse_bits_u16),
        "lanes8_reverse_bits_u32" => lanes_u32_to_u32(rounds, 8192, lanes8_reverse_bits_u32),
        "lanes8_round_even_f32" => lanes_f32_to_f32(rounds, 8192, lanes8_round_even_f32),
        "lanes8_round_even_f64" => lanes_f64_to_f64(rounds, 8192, lanes8_round_even_f64),
        "lanes8_sitofp_i16_to_f32" => lanes_i16_to_f32(rounds, 8192, lanes8_sitofp_i16_to_f32),
        "lanes8_sitofp_i16_to_f64" => lanes_i16_to_f64(rounds, 8192, lanes8_sitofp_i16_to_f64),
        "lanes8_sitofp_i32_to_f32" => lanes_i32_to_f32(rounds, 8192, lanes8_sitofp_i32_to_f32),
        "lanes8_sitofp_i32_to_f64" => lanes_i32_to_f64(rounds, 8192, lanes8_sitofp_i32_to_f64),
        "lanes8_sitofp_i64_to_f32" => lanes_i64_to_f32(rounds, 8192, lanes8_sitofp_i64_to_f32),
        "lanes8_sitofp_i64_to_f64" => lanes_i64_to_f64(rounds, 8192, lanes8_sitofp_i64_to_f64),
        "lanes8_sitofp_i8_to_f32" => lanes_i8_to_f32(rounds, 8192, lanes8_sitofp_i8_to_f32),
        "lanes8_sitofp_i8_to_f64" => lanes_i8_to_f64(rounds, 8192, lanes8_sitofp_i8_to_f64),
        "lanes8_sqrt_f32" => lanes_f32_to_f32(rounds, 8192, lanes8_sqrt_f32),
        "lanes8_sqrt_f64" => lanes_f64_to_f64(rounds, 8192, lanes8_sqrt_f64),
        "lanes8_sub_f32_f32" => lanes_f32_f32_to_f32(rounds, 8192, lanes8_sub_f32_f32),
        "lanes8_sub_f64_f64" => lanes_f64_f64_to_f64(rounds, 8192, lanes8_sub_f64_f64),
        "lanes8_swap_bytes_u16" => lanes_u16_to_u16(rounds, 8192, lanes8_swap_bytes_u16),
        "lanes8_swap_bytes_u32" => lanes_u32_to_u32(rounds, 8192, lanes8_swap_bytes_u32),
        "lanes8_trailing_zeros_u16" => lanes_u16_to_u16(rounds, 8192, lanes8_trailing_zeros_u16),
        "lanes8_trailing_zeros_u32" => lanes_u32_to_u32(rounds, 8192, lanes8_trailing_zeros_u32),
        "lanes8_trunc_f32" => lanes_f32_to_f32(rounds, 8192, lanes8_trunc_f32),
        "lanes8_trunc_f64" => lanes_f64_to_f64(rounds, 8192, lanes8_trunc_f64),
        "lanes8_uitofp_u16_to_f32" => lanes_u16_to_f32(rounds, 8192, lanes8_uitofp_u16_to_f32),
        "lanes8_uitofp_u16_to_f64" => lanes_u16_to_f64(rounds, 8192, lanes8_uitofp_u16_to_f64),
        "lanes8_uitofp_u32_to_f32" => lanes_u32_to_f32(rounds, 8192, lanes8_uitofp_u32_to_f32),
        "lanes8_uitofp_u32_to_f64" => lanes_u32_to_f64(rounds, 8192, lanes8_uitofp_u32_to_f64),
        "lanes8_uitofp_u64_to_f32" => lanes_u64_to_f32(rounds, 8192, lanes8_uitofp_u64_to_f32),
        "lanes8_uitofp_u64_to_f64" => lanes_u64_to_f64(rounds, 8192, lanes8_uitofp_u64_to_f64),
        "lanes8_uitofp_u8_to_f32" => lanes_u8_to_f32(rounds, 8192, lanes8_uitofp_u8_to_f32),
        "lanes8_uitofp_u8_to_f64" => lanes_u8_to_f64(rounds, 8192, lanes8_uitofp_u8_to_f64),
        "last_between_i32" => time_last_between_i32(rounds),
        "last_between_i64" => time_last_between_i64(rounds),
        "last_between_u8" => time_last_between_u8(rounds),
        "last_high_i32" => time_last_high_i32(rounds),
        "last_high_i64" => time_last_high_i64(rounds),
        "last_high_u8" => time_last_high_u8(rounds),
        "last_matching_i32" => time_last_matching_i32(rounds),
        "last_matching_i64" => time_last_matching_i64(rounds),
        "last_matching_u8" => time_last_matching_u8(rounds),
        "last_quotient_i32" => time_last_quotient_i32(rounds),
        "last_quotient_i64" => time_last_quotient_i64(rounds),
        "last_quotient_u8" => time_last_quotient_u8(rounds),
        "last_three_i32" => time_last_three_i32(rounds),
        "last_three_i64" => time_last_three_i64(rounds),
        "last_three_scaled_i32" => time_last_three_scaled_i32(rounds),
        "last_three_scaled_i64" => time_last_three_scaled_i64(rounds),
        "last_three_scaled_u8" => time_last_three_scaled_u8(rounds),
        "last_three_u8" => time_last_three_u8(rounds),
        "last_with_mix_i32" => time_last_with_mix_i32(rounds),
        "last_with_mix_i64" => time_last_with_mix_i64(rounds),
        "last_with_mix_u8" => time_last_with_mix_u8(rounds),
        "max_from_0_f32_1024" => fold_f32_to_f32(rounds, 1024, max_from_0_f32_1024),
        "max_from_0_f32_30" => fold_f32_to_f32(rounds, 30, max_from_0_f32_30),
        "max_from_1000_u32_256" => fold_u32_to_u32(rounds, 256, max_from_1000_u32_256),
        "max_from_100_i32_1024" => fold_i32_to_i32(rounds, 1024, max_from_100_i32_1024),
        "max_from_100_u32_1024" => fold_u32_to_u32(rounds, 1024, max_from_100_u32_1024),
        "max_from_neg10000000_f32" => fold_f32_to_f32(rounds, 8192, max_from_neg10000000_f32),
        "max_from_neg1000_f32" => fold_f32_to_f32(rounds, 8192, max_from_neg1000_f32),
        "max_from_seed_f32" => fold_f32_to_f32(rounds, 8192, max_from_seed_f32),
        "max_from_seed_i32" => fold_i32_to_i32(rounds, 8192, max_from_seed_i32),
        "max_from_seed_i32_1024" => fold_i32_to_i32(rounds, 1024, max_from_seed_i32_1024),
        "max_from_seed_u32" => fold_u32_to_u32(rounds, 8192, max_from_seed_u32),
        "max_from_seed_u32_1024" => fold_u32_to_u32(rounds, 1024, max_from_seed_u32_1024),
        "min_from_0_f32_1024" => fold_f32_to_f32(rounds, 1024, min_from_0_f32_1024),
        "min_from_1000_i32_256" => fold_i32_to_i32(rounds, 256, min_from_1000_i32_256),
        "min_from_100_i32_1024" => fold_i32_to_i32(rounds, 1024, min_from_100_i32_1024),
        "min_from_100_u32_1024" => fold_u32_to_u32(rounds, 1024, min_from_100_u32_1024),
        "min_from_990_f32" => fold_f32_to_f32(rounds, 8192, min_from_990_f32),
        "min_from_neg10000000_f32" => fold_f32_to_f32(rounds, 8192, min_from_neg10000000_f32),
        "min_from_seed_f32" => fold_f32_to_f32(rounds, 8192, min_from_seed_f32),
        "min_from_seed_i32" => fold_i32_to_i32(rounds, 8192, min_from_seed_i32),
        "min_from_seed_i32_1024" => fold_i32_to_i32(rounds, 1024, min_from_seed_i32_1024),
        "min_from_seed_u32" => fold_u32_to_u32(rounds, 8192, min_from_seed_u32),
        "min_from_seed_u32_1024" => fold_u32_to_u32(rounds, 1024, min_from_seed_u32_1024),
        "minimum_3_i16" => time_minimum_3_i16(rounds),
        "minimum_3_i8" => time_minimum_3_i8(rounds),
        "minimum_5_i16" => time_minimum_5_i16(rounds),
        "minimum_5_i8" => time_minimum_5_i8(rounds),
        "mixed_splats" => time_mixed_splats(rounds),
        "ordered_2" => time_ordered_2(rounds),
        "ordered_3" => time_ordered_3(rounds),
        "ordered_4" => time_ordered_4(rounds),
        "ordered_8" => time_ordered_8(rounds),
        "remainder_5_i32" => time_remainder_5_i32(rounds),
        "row_increment_sum" => time_row_increment_sum(rounds),
        "scaled_add_disjoint_2" => time_scaled_add_disjoint_2(rounds),
        "scaled_add_disjoint_3" => time_scaled_add_disjoint_3(rounds),
        "scaled_add_disjoint_4" => time_scaled_add_disjoint_4(rounds),
        "self_scaled_add_disjoint_2" => time_self_scaled_add_disjoint_2(rounds),
        "self_scaled_add_disjoint_3" => time_self_scaled_add_disjoint_3(rounds),
        "self_scaled_add_disjoint_4" => time_self_scaled_add_disjoint_4(rounds),
        "slide_backward_1000" => time_slide(rounds, 1000, 3000, 2000, 1000, 0),
        "slide_backward_32" => time_slide(rounds, 32, 96, 64, 32, 0),
        "slide_forward_1000" => time_slide(rounds, 1000, 0, 1000, 2000, 3000),
        "slide_forward_32" => time_slide(rounds, 32, 0, 32, 64, 96),
        "slide_in_place_1000" => time_slide(rounds, 1000, 0, 1000, 2000, 0),
        "slide_in_place_32" => time_slide(rounds, 32, 0, 32, 64, 0),
        "slide_lag_1000" => time_slide(rounds, 1000, 2, 2000, 3000, 0),
        "slide_lag_32" => time_slide(rounds, 32, 2, 64, 96, 0),
        "slide_lead_1000" => time_slide(rounds, 1000, 0, 2000, 3000, 2),
        "slide_lead_32" => time_slide(rounds, 32, 0, 64, 96, 2),
        "splat_square" => time_splat_square(rounds),
        "split_filter_f32" => time_split_filter_f32(rounds),
        "split_filter_f64" => time_split_filter_f64(rounds),
        "split_filter_i32" => time_split_filter_i32(rounds),
        "split_filter_i64" => time_split_filter_i64(rounds),
        "split_filter_u16" => time_split_filter_u16(rounds),
        "split_filter_u8" => time_split_filter_u8(rounds),
        "spread_0001" => lanes_f32_to_f32(rounds, 8192, spread_0001),
        "spread_0010" => lanes_f32_to_f32(rounds, 8192, spread_0010),
        "spread_0011" => lanes_f32_to_f32(rounds, 8192, spread_0011),
        "spread_0100" => lanes_f32_to_f32(rounds, 8192, spread_0100),
        "spread_0101" => lanes_f32_to_f32(rounds, 8192, spread_0101),
        "spread_0110" => lanes_f32_to_f32(rounds, 8192, spread_0110),
        "spread_0111" => lanes_f32_to_f32(rounds, 8192, spread_0111),
        "spread_1000" => lanes_f32_to_f32(rounds, 8192, spread_1000),
        "spread_1001" => lanes_f32_to_f32(rounds, 8192, spread_1001),
        "spread_1010" => lanes_f32_to_f32(rounds, 8192, spread_1010),
        "spread_1011" => lanes_f32_to_f32(rounds, 8192, spread_1011),
        "spread_1100" => lanes_f32_to_f32(rounds, 8192, spread_1100),
        "spread_1101" => lanes_f32_to_f32(rounds, 8192, spread_1101),
        "spread_1110" => lanes_f32_to_f32(rounds, 8192, spread_1110),
        "start_loaded_f32_1000" => time_start_loaded_f32(rounds, 1000),
        "start_loaded_f32_12" => time_start_loaded_f32(rounds, 12),
        "start_loaded_f32_16" => time_start_loaded_f32(rounds, 16),
        "start_loaded_f32_20" => time_start_loaded_f32(rounds, 20),
        "start_loaded_f32_200" => time_start_loaded_f32(rounds, 200),
        "start_loaded_f32_24" => time_start_loaded_f32(rounds, 24),
        "start_loaded_f32_28" => time_start_loaded_f32(rounds, 28),
        "start_loaded_f32_32" => time_start_loaded_f32(rounds, 32),
        "start_loaded_f32_36" => time_start_loaded_f32(rounds, 36),
        "start_loaded_f32_4" => time_start_loaded_f32(rounds, 4),
        "start_loaded_f32_40" => time_start_loaded_f32(rounds, 40),
        "start_loaded_f32_44" => time_start_loaded_f32(rounds, 44),
        "start_loaded_f32_48" => time_start_loaded_f32(rounds, 48),
        "start_loaded_f32_52" => time_start_loaded_f32(rounds, 52),
        "start_loaded_f32_56" => time_start_loaded_f32(rounds, 56),
        "start_loaded_f32_60" => time_start_loaded_f32(rounds, 60),
        "start_loaded_f32_64" => time_start_loaded_f32(rounds, 64),
        "start_loaded_f32_8" => time_start_loaded_f32(rounds, 8),
        "start_loaded_u32_1000" => time_start_loaded_u32(rounds, 1000),
        "start_loaded_u32_12" => time_start_loaded_u32(rounds, 12),
        "start_loaded_u32_16" => time_start_loaded_u32(rounds, 16),
        "start_loaded_u32_20" => time_start_loaded_u32(rounds, 20),
        "start_loaded_u32_200" => time_start_loaded_u32(rounds, 200),
        "start_loaded_u32_24" => time_start_loaded_u32(rounds, 24),
        "start_loaded_u32_28" => time_start_loaded_u32(rounds, 28),
        "start_loaded_u32_32" => time_start_loaded_u32(rounds, 32),
        "start_loaded_u32_36" => time_start_loaded_u32(rounds, 36),
        "start_loaded_u32_4" => time_start_loaded_u32(rounds, 4),
        "start_loaded_u32_40" => time_start_loaded_u32(rounds, 40),
        "start_loaded_u32_44" => time_start_loaded_u32(rounds, 44),
        "start_loaded_u32_48" => time_start_loaded_u32(rounds, 48),
        "start_loaded_u32_52" => time_start_loaded_u32(rounds, 52),
        "start_loaded_u32_56" => time_start_loaded_u32(rounds, 56),
        "start_loaded_u32_60" => time_start_loaded_u32(rounds, 60),
        "start_loaded_u32_64" => time_start_loaded_u32(rounds, 64),
        "start_loaded_u32_8" => time_start_loaded_u32(rounds, 8),
        "start_rows_f32_1000" => time_start_rows_f32(rounds, 1000),
        "start_rows_f32_12" => time_start_rows_f32(rounds, 12),
        "start_rows_f32_16" => time_start_rows_f32(rounds, 16),
        "start_rows_f32_20" => time_start_rows_f32(rounds, 20),
        "start_rows_f32_200" => time_start_rows_f32(rounds, 200),
        "start_rows_f32_24" => time_start_rows_f32(rounds, 24),
        "start_rows_f32_28" => time_start_rows_f32(rounds, 28),
        "start_rows_f32_32" => time_start_rows_f32(rounds, 32),
        "start_rows_f32_36" => time_start_rows_f32(rounds, 36),
        "start_rows_f32_4" => time_start_rows_f32(rounds, 4),
        "start_rows_f32_40" => time_start_rows_f32(rounds, 40),
        "start_rows_f32_44" => time_start_rows_f32(rounds, 44),
        "start_rows_f32_48" => time_start_rows_f32(rounds, 48),
        "start_rows_f32_52" => time_start_rows_f32(rounds, 52),
        "start_rows_f32_56" => time_start_rows_f32(rounds, 56),
        "start_rows_f32_60" => time_start_rows_f32(rounds, 60),
        "start_rows_f32_64" => time_start_rows_f32(rounds, 64),
        "start_rows_f32_8" => time_start_rows_f32(rounds, 8),
        "start_rows_u32_1000" => time_start_rows_u32(rounds, 1000),
        "start_rows_u32_12" => time_start_rows_u32(rounds, 12),
        "start_rows_u32_16" => time_start_rows_u32(rounds, 16),
        "start_rows_u32_20" => time_start_rows_u32(rounds, 20),
        "start_rows_u32_200" => time_start_rows_u32(rounds, 200),
        "start_rows_u32_24" => time_start_rows_u32(rounds, 24),
        "start_rows_u32_28" => time_start_rows_u32(rounds, 28),
        "start_rows_u32_32" => time_start_rows_u32(rounds, 32),
        "start_rows_u32_36" => time_start_rows_u32(rounds, 36),
        "start_rows_u32_4" => time_start_rows_u32(rounds, 4),
        "start_rows_u32_40" => time_start_rows_u32(rounds, 40),
        "start_rows_u32_44" => time_start_rows_u32(rounds, 44),
        "start_rows_u32_48" => time_start_rows_u32(rounds, 48),
        "start_rows_u32_52" => time_start_rows_u32(rounds, 52),
        "start_rows_u32_56" => time_start_rows_u32(rounds, 56),
        "start_rows_u32_60" => time_start_rows_u32(rounds, 60),
        "start_rows_u32_64" => time_start_rows_u32(rounds, 64),
        "start_rows_u32_8" => time_start_rows_u32(rounds, 8),
        "start_zero_f32_1000" => time_start_zero_f32(rounds, 1000),
        "start_zero_f32_12" => time_start_zero_f32(rounds, 12),
        "start_zero_f32_16" => time_start_zero_f32(rounds, 16),
        "start_zero_f32_20" => time_start_zero_f32(rounds, 20),
        "start_zero_f32_200" => time_start_zero_f32(rounds, 200),
        "start_zero_f32_24" => time_start_zero_f32(rounds, 24),
        "start_zero_f32_28" => time_start_zero_f32(rounds, 28),
        "start_zero_f32_32" => time_start_zero_f32(rounds, 32),
        "start_zero_f32_36" => time_start_zero_f32(rounds, 36),
        "start_zero_f32_4" => time_start_zero_f32(rounds, 4),
        "start_zero_f32_40" => time_start_zero_f32(rounds, 40),
        "start_zero_f32_44" => time_start_zero_f32(rounds, 44),
        "start_zero_f32_48" => time_start_zero_f32(rounds, 48),
        "start_zero_f32_52" => time_start_zero_f32(rounds, 52),
        "start_zero_f32_56" => time_start_zero_f32(rounds, 56),
        "start_zero_f32_60" => time_start_zero_f32(rounds, 60),
        "start_zero_f32_64" => time_start_zero_f32(rounds, 64),
        "start_zero_f32_8" => time_start_zero_f32(rounds, 8),
        "start_zero_u32_1000" => time_start_zero_u32(rounds, 1000),
        "start_zero_u32_12" => time_start_zero_u32(rounds, 12),
        "start_zero_u32_16" => time_start_zero_u32(rounds, 16),
        "start_zero_u32_20" => time_start_zero_u32(rounds, 20),
        "start_zero_u32_200" => time_start_zero_u32(rounds, 200),
        "start_zero_u32_24" => time_start_zero_u32(rounds, 24),
        "start_zero_u32_28" => time_start_zero_u32(rounds, 28),
        "start_zero_u32_32" => time_start_zero_u32(rounds, 32),
        "start_zero_u32_36" => time_start_zero_u32(rounds, 36),
        "start_zero_u32_4" => time_start_zero_u32(rounds, 4),
        "start_zero_u32_40" => time_start_zero_u32(rounds, 40),
        "start_zero_u32_44" => time_start_zero_u32(rounds, 44),
        "start_zero_u32_48" => time_start_zero_u32(rounds, 48),
        "start_zero_u32_52" => time_start_zero_u32(rounds, 52),
        "start_zero_u32_56" => time_start_zero_u32(rounds, 56),
        "start_zero_u32_60" => time_start_zero_u32(rounds, 60),
        "start_zero_u32_64" => time_start_zero_u32(rounds, 64),
        "start_zero_u32_8" => time_start_zero_u32(rounds, 8),
        "stream_add_1_i32_4" => write_i32_to_i32(rounds, 4, stream_add_1_i32_4),
        "stream_add_1_i32_5" => write_i32_to_i32(rounds, 5, stream_add_1_i32_5),
        "stream_add_1_i64_5" => write_i64_to_i64(rounds, 5, stream_add_1_i64_5),
        "stream_add_2_i16" => write_i16_to_i16(rounds, 8192, stream_add_2_i16),
        "stream_add_2_i8" => write_i8_to_i8(rounds, 8192, stream_add_2_i8),
        "stream_add_42_i32" => write_i32_to_i32(rounds, 8192, stream_add_42_i32),
        "stream_add_42_i64_1000" => write_i64_to_i64(rounds, 1000, stream_add_42_i64_1000),
        "stream_add_i32" => write_i32_i32_to_i32(rounds, 8192, stream_add_i32),
        "stream_add_i32_128" => write_i32_i32_to_i32(rounds, 128, stream_add_i32_128),
        "stream_add_i32_200" => write_i32_i32_to_i32(rounds, 200, stream_add_i32_200),
        "stream_add_i32_256" => write_i32_i32_to_i32(rounds, 256, stream_add_i32_256),
        "stream_add_i32_430" => write_i32_i32_to_i32(rounds, 430, stream_add_i32_430),
        "stream_add_i32_431" => write_i32_i32_to_i32(rounds, 431, stream_add_i32_431),
        "stream_add_i32_8" => write_i32_i32_to_i32(rounds, 8, stream_add_i32_8),
        "stream_add_i64_128" => write_i64_i64_to_i64(rounds, 128, stream_add_i64_128),
        "stream_add_i64_431" => write_i64_i64_to_i64(rounds, 431, stream_add_i64_431),
        "stream_add_i8_1024" => write_i8_i8_to_i8(rounds, 1024, stream_add_i8_1024),
        "stream_and_1_i8_100" => write_i8_to_i8(rounds, 100, stream_and_1_i8_100),
        "stream_broadcast_i32" => write_i32_scalar(rounds, 8192, stream_broadcast_i32),
        "stream_broadcast_i32_1024" => write_i32_scalar(rounds, 1024, stream_broadcast_i32_1024),
        "stream_broadcast_i64_1024" => write_i64_scalar(rounds, 1024, stream_broadcast_i64_1024),
        "stream_broadcast_i64_1025" => write_i64_scalar(rounds, 1025, stream_broadcast_i64_1025),
        "stream_broadcast_i8" => write_i8_scalar(rounds, 8192, stream_broadcast_i8),
        "stream_copy_f32_400" => write_f32_to_f32(rounds, 400, stream_copy_f32_400),
        "stream_copy_i32" => write_i32_to_i32(rounds, 8192, stream_copy_i32),
        "stream_copy_i32_20" => write_i32_to_i32(rounds, 20, stream_copy_i32_20),
        "stream_copy_i64" => write_i64_to_i64(rounds, 8192, stream_copy_i64),
        "stream_copy_i8" => write_i8_to_i8(rounds, 8192, stream_copy_i8),
        "stream_copy_i8_1024" => write_i8_to_i8(rounds, 1024, stream_copy_i8_1024),
        "stream_copy_i8_17" => write_i8_to_i8(rounds, 17, stream_copy_i8_17),
        "stream_copy_i8_18" => write_i8_to_i8(rounds, 18, stream_copy_i8_18),
        "stream_copy_i8_19" => write_i8_to_i8(rounds, 19, stream_copy_i8_19),
        "stream_copy_i8_20" => write_i8_to_i8(rounds, 20, stream_copy_i8_20),
        "stream_copy_i8_34" => write_i8_to_i8(rounds, 34, stream_copy_i8_34),
        "stream_fadd_1_f64" => write_f64_to_f64(rounds, 8192, stream_fadd_1_f64),
        "stream_fadd_3_f32_100" => write_f32_to_f32(rounds, 100, stream_fadd_3_f32_100),
        "stream_fadd_f32" => write_f32_f32_to_f32(rounds, 8192, stream_fadd_f32),
        "stream_fadd_f32_16" => write_f32_f32_to_f32(rounds, 16, stream_fadd_f32_16),
        "stream_fadd_f32_400" => write_f32_f32_to_f32(rounds, 400, stream_fadd_f32_400),
        "stream_fadd_f32_431" => write_f32_f32_to_f32(rounds, 431, stream_fadd_f32_431),
        "stream_fadd_f64" => write_f64_f64_to_f64(rounds, 8192, stream_fadd_f64),
        "stream_fadd_f64_431" => write_f64_f64_to_f64(rounds, 431, stream_fadd_f64_431),
        "stream_fdiv_3_f32_100" => write_f32_to_f32(rounds, 100, stream_fdiv_3_f32_100),
        "stream_fill_0_i32" => write_i32(rounds, 8192, stream_fill_0_i32),
        "stream_fill_0_i32_1030" => write_i32(rounds, 1030, stream_fill_0_i32_1030),
        "stream_fill_0_i32_15" => write_i32(rounds, 15, stream_fill_0_i32_15),
        "stream_fill_0_i64_3" => write_i64(rounds, 3, stream_fill_0_i64_3),
        "stream_fill_0_i8" => write_i8(rounds, 8192, stream_fill_0_i8),
        "stream_fill_0_i8_100" => write_i8(rounds, 100, stream_fill_0_i8_100),
        "stream_fill_1_i16_15" => write_i16(rounds, 15, stream_fill_1_i16_15),
        "stream_fill_1_i16_255" => write_i16(rounds, 255, stream_fill_1_i16_255),
        "stream_fill_1_i16_257" => write_i16(rounds, 257, stream_fill_1_i16_257),
        "stream_fill_1_i16_65535" => write_i16(rounds, 65535, stream_fill_1_i16_65535),
        "stream_fill_1_i16_65537" => write_i16(rounds, 65537, stream_fill_1_i16_65537),
        "stream_fill_1_i32_1024" => write_i32(rounds, 1024, stream_fill_1_i32_1024),
        "stream_fill_1_i32_16" => write_i32(rounds, 16, stream_fill_1_i32_16),
        "stream_fill_1_i32_17" => write_i32(rounds, 17, stream_fill_1_i32_17),
        "stream_fill_1_i32_7" => write_i32(rounds, 7, stream_fill_1_i32_7),
        "stream_fill_1_i64" => write_i64(rounds, 8192, stream_fill_1_i64),
        "stream_fill_1_i64_1024" => write_i64(rounds, 1024, stream_fill_1_i64_1024),
        "stream_fill_1_i8" => write_i8(rounds, 8192, stream_fill_1_i8),
        "stream_fill_1_i8_1024" => write_i8(rounds, 1024, stream_fill_1_i8_1024),
        "stream_fill_1_i8_1039" => write_i8(rounds, 1039, stream_fill_1_i8_1039),
        "stream_fill_1_i8_64" => write_i8(rounds, 64, stream_fill_1_i8_64),
        "stream_fill_42_i32" => write_i32(rounds, 8192, stream_fill_42_i32),
        "stream_fmul_3_f32" => write_f32_to_f32(rounds, 8192, stream_fmul_3_f32),
        "stream_fmul_3_f32_100" => write_f32_to_f32(rounds, 100, stream_fmul_3_f32_100),
        "stream_fmul_3_f64" => write_f64_to_f64(rounds, 8192, stream_fmul_3_f64),
        "stream_fmul_3_f64_9" => write_f64_to_f64(rounds, 9, stream_fmul_3_f64_9),
        "stream_fmul_f32" => write_f32_f32_to_f32(rounds, 8192, stream_fmul_f32),
        "stream_fmul_f32_16" => write_f32_f32_to_f32(rounds, 16, stream_fmul_f32_16),
        "stream_fmul_f32_400" => write_f32_f32_to_f32(rounds, 400, stream_fmul_f32_400),
        "stream_fmul_scalar_f32_256" => {
            write_f32_to_f32_scalar(rounds, 256, stream_fmul_scalar_f32_256)
        }
        "stream_fpext_f32_to_f64" => write_f32_to_f64(rounds, 8192, stream_fpext_f32_to_f64),
        "stream_fptrunc_f64_to_f32" => write_f64_to_f32(rounds, 8192, stream_fptrunc_f64_to_f32),
        "stream_fsub_3_f32_100" => write_f32_to_f32(rounds, 100, stream_fsub_3_f32_100),
        "stream_fsub_f32_16" => write_f32_f32_to_f32(rounds, 16, stream_fsub_f32_16),
        "stream_fsub_f32_400" => write_f32_f32_to_f32(rounds, 400, stream_fsub_f32_400),
        "stream_iota_i16" => write_i16(rounds, 8192, stream_iota_i16),
        "stream_iota_i32" => write_i32(rounds, 8192, stream_iota_i32),
        "stream_iota_i32_1024" => write_i32(rounds, 1024, stream_iota_i32_1024),
        "stream_iota_i32_17" => write_i32(rounds, 17, stream_iota_i32_17),
        "stream_iota_i64" => write_i64(rounds, 8192, stream_iota_i64),
        "stream_iota_i64_19" => write_i64(rounds, 19, stream_iota_i64_19),
        "stream_iota_i8" => write_i8(rounds, 8192, stream_iota_i8),
        "stream_iota_i8_10015" => write_i8(rounds, 10015, stream_iota_i8_10015),
        "stream_iota_i8_7" => write_i8(rounds, 7, stream_iota_i8_7),
        "stream_max_f32" => write_f32_f32_to_f32(rounds, 8192, stream_max_f32),
        "stream_max_f32_4096" => write_f32_f32_to_f32(rounds, 4096, stream_max_f32_4096),
        "stream_max_f64_4096" => write_f64_f64_to_f64(rounds, 4096, stream_max_f64_4096),
        "stream_max_i32" => write_i32_i32_to_i32(rounds, 8192, stream_max_i32),
        "stream_max_u32" => write_u32_u32_to_u32(rounds, 8192, stream_max_u32),
        "stream_min_f32" => write_f32_f32_to_f32(rounds, 8192, stream_min_f32),
        "stream_min_f32_4096" => write_f32_f32_to_f32(rounds, 4096, stream_min_f32_4096),
        "stream_min_f64_4096" => write_f64_f64_to_f64(rounds, 4096, stream_min_f64_4096),
        "stream_min_i32" => write_i32_i32_to_i32(rounds, 8192, stream_min_i32),
        "stream_min_u32" => write_u32_u32_to_u32(rounds, 8192, stream_min_u32),
        "stream_mul_3_i32" => write_i32_to_i32(rounds, 8192, stream_mul_3_i32),
        "stream_mul_i32" => write_i32_i32_to_i32(rounds, 8192, stream_mul_i32),
        "stream_negate_f32" => write_f32_to_f32(rounds, 8192, stream_negate_f32),
        "stream_negate_f32_100" => write_f32_to_f32(rounds, 100, stream_negate_f32_100),
        "stream_or_1_i8_100" => write_i8_to_i8(rounds, 100, stream_or_1_i8_100),
        "stream_sdiv_3_i64_1024" => write_i64_to_i64(rounds, 1024, stream_sdiv_3_i64_1024),
        "stream_sdiv_3_i64_1025" => write_i64_to_i64(rounds, 1025, stream_sdiv_3_i64_1025),
        "stream_sdiv_3_i8_100" => write_i8_to_i8(rounds, 100, stream_sdiv_3_i8_100),
        "stream_sdiv_i64_1024" => write_i64_i64_to_i64_nonzero(rounds, 1024, stream_sdiv_i64_1024),
        "stream_sdiv_i64_1025" => write_i64_i64_to_i64_nonzero(rounds, 1025, stream_sdiv_i64_1025),
        "stream_sdiv_i8" => write_i8_i8_to_i8_nonzero(rounds, 8192, stream_sdiv_i8),
        "stream_sdiv_neg1_i64_1024" => write_i64_to_i64(rounds, 1024, stream_sdiv_neg1_i64_1024),
        "stream_sdiv_neg1_i64_1025" => write_i64_to_i64(rounds, 1025, stream_sdiv_neg1_i64_1025),
        "stream_sdiv_scalar_i64_1024" => {
            write_i64_to_i64_scalar(rounds, 1024, stream_sdiv_scalar_i64_1024)
        }
        "stream_sdiv_scalar_i64_1025" => {
            write_i64_to_i64_scalar(rounds, 1025, stream_sdiv_scalar_i64_1025)
        }
        "stream_sext_i16_to_i32_1024" => {
            write_i16_to_i32(rounds, 1024, stream_sext_i16_to_i32_1024)
        }
        "stream_sext_i32_to_i64" => write_i32_to_i64(rounds, 8192, stream_sext_i32_to_i64),
        "stream_sext_i8_to_i32" => write_i8_to_i32(rounds, 8192, stream_sext_i8_to_i32),
        "stream_sitofp_i32_to_f32" => write_i32_to_f32(rounds, 8192, stream_sitofp_i32_to_f32),
        "stream_sitofp_i8_to_f32" => write_i8_to_f32(rounds, 8192, stream_sitofp_i8_to_f32),
        "stream_trunc_i64_to_i32" => write_i64_to_i32(rounds, 8192, stream_trunc_i64_to_i32),
        "stream_trunc_i64_to_i8" => write_i64_to_i8(rounds, 8192, stream_trunc_i64_to_i8),
        "stream_udiv_3_u8_100" => write_u8_to_u8(rounds, 100, stream_udiv_3_u8_100),
        "stream_udiv_u64_1024" => write_u64_u64_to_u64_nonzero(rounds, 1024, stream_udiv_u64_1024),
        "stream_udiv_u8_3" => write_u8_u8_to_u8_nonzero(rounds, 3, stream_udiv_u8_3),
        "stream_uitofp_u16_to_f32" => write_u16_to_f32(rounds, 8192, stream_uitofp_u16_to_f32),
        "stream_uitofp_u32_to_f32" => write_u32_to_f32(rounds, 8192, stream_uitofp_u32_to_f32),
        "stream_uitofp_u64_to_f64_256" => {
            write_u64_to_f64(rounds, 256, stream_uitofp_u64_to_f64_256)
        }
        "stream_wrapping_add_1_i16_5" => write_i16_to_i16(rounds, 5, stream_wrapping_add_1_i16_5),
        "stream_wrapping_add_1_i32_1024" => {
            write_i32_to_i32(rounds, 1024, stream_wrapping_add_1_i32_1024)
        }
        "stream_wrapping_add_1_i32_16" => {
            write_i32_to_i32(rounds, 16, stream_wrapping_add_1_i32_16)
        }
        "stream_wrapping_add_1_i32_4" => write_i32_to_i32(rounds, 4, stream_wrapping_add_1_i32_4),
        "stream_wrapping_add_1_i8_100" => write_i8_to_i8(rounds, 100, stream_wrapping_add_1_i8_100),
        "stream_wrapping_add_1_i8_5" => write_i8_to_i8(rounds, 5, stream_wrapping_add_1_i8_5),
        "stream_wrapping_add_i16" => write_i16_i16_to_i16(rounds, 8192, stream_wrapping_add_i16),
        "stream_wrapping_add_i16_32" => {
            write_i16_i16_to_i16(rounds, 32, stream_wrapping_add_i16_32)
        }
        "stream_wrapping_add_i32" => write_i32_i32_to_i32(rounds, 8192, stream_wrapping_add_i32),
        "stream_wrapping_add_i32_1024" => {
            write_i32_i32_to_i32(rounds, 1024, stream_wrapping_add_i32_1024)
        }
        "stream_wrapping_add_i32_16" => {
            write_i32_i32_to_i32(rounds, 16, stream_wrapping_add_i32_16)
        }
        "stream_wrapping_add_i8" => write_i8_i8_to_i8(rounds, 8192, stream_wrapping_add_i8),
        "stream_wrapping_add_i8_64" => write_i8_i8_to_i8(rounds, 64, stream_wrapping_add_i8_64),
        "stream_wrapping_add_i8_7" => write_i8_i8_to_i8(rounds, 7, stream_wrapping_add_i8_7),
        "stream_wrapping_add_scalar_i16_1024" => {
            write_i16_to_i16_scalar(rounds, 1024, stream_wrapping_add_scalar_i16_1024)
        }
        "stream_wrapping_add_scalar_i32_1024" => {
            write_i32_to_i32_scalar(rounds, 1024, stream_wrapping_add_scalar_i32_1024)
        }
        "stream_wrapping_mul_3_i64_3" => write_i64_to_i64(rounds, 3, stream_wrapping_mul_3_i64_3),
        "stream_wrapping_mul_3_i64_7" => write_i64_to_i64(rounds, 7, stream_wrapping_mul_3_i64_7),
        "stream_wrapping_mul_3_i8" => write_i8_to_i8(rounds, 8192, stream_wrapping_mul_3_i8),
        "stream_wrapping_mul_3_i8_100" => write_i8_to_i8(rounds, 100, stream_wrapping_mul_3_i8_100),
        "stream_wrapping_mul_i16_32" => {
            write_i16_i16_to_i16(rounds, 32, stream_wrapping_mul_i16_32)
        }
        "stream_wrapping_sub_1_i8_100" => write_i8_to_i8(rounds, 100, stream_wrapping_sub_1_i8_100),
        "stream_xor_1_i8_100" => write_i8_to_i8(rounds, 100, stream_xor_1_i8_100),
        "stream_zext_u32_to_i64" => write_u32_to_i64(rounds, 8192, stream_zext_u32_to_i64),
        "stream_zext_u8_to_i16" => write_u8_to_i16(rounds, 8192, stream_zext_u8_to_i16),
        "sum_f32" => fold_f32_to_f32(rounds, 8192, sum_f32),
        "sum_f32_15" => fold_f32_to_f32(rounds, 15, sum_f32_15),
        "sum_f32_200" => fold_f32_to_f32(rounds, 200, sum_f32_200),
        "sum_f32_256" => fold_f32_to_f32(rounds, 256, sum_f32_256),
        "sum_f64" => fold_f64_to_f64(rounds, 8192, sum_f64),
        "sum_i16_to_i32" => fold_i16_to_i32(rounds, 8192, sum_i16_to_i32),
        "sum_i16_to_i64" => fold_i16_to_i64(rounds, 8192, sum_i16_to_i64),
        "sum_i32" => fold_i32_to_i32(rounds, 8192, sum_i32),
        "sum_i32_255" => fold_i32_to_i32(rounds, 255, sum_i32_255),
        "sum_i32_to_i64" => fold_i32_to_i64(rounds, 8192, sum_i32_to_i64),
        "sum_i64" => fold_i64_to_i64(rounds, 8192, sum_i64),
        "sum_u32_to_i64" => fold_u32_to_i64(rounds, 8192, sum_u32_to_i64),
        "sum_u8_to_i32" => fold_u8_to_i32(rounds, 8192, sum_u8_to_i32),
        "sum_u8_to_i64" => fold_u8_to_i64(rounds, 8192, sum_u8_to_i64),
        "sum_wrap_i16" => fold_i16_to_i16(rounds, 8192, sum_wrap_i16),
        "sum_wrap_i16_4092" => fold_i16_to_i16(rounds, 4092, sum_wrap_i16_4092),
        "sum_wrap_i16_to_i32" => fold_i16_to_i32(rounds, 8192, sum_wrap_i16_to_i32),
        "sum_wrap_i32" => fold_i32_to_i32(rounds, 8192, sum_wrap_i32),
        "sum_wrap_i32_256" => fold_i32_to_i32(rounds, 256, sum_wrap_i32_256),
        "sum_wrap_i32_257" => fold_i32_to_i32(rounds, 257, sum_wrap_i32_257),
        "sum_wrap_i32_32" => fold_i32_to_i32(rounds, 32, sum_wrap_i32_32),
        "sum_wrap_i32_4" => fold_i32_to_i32(rounds, 4, sum_wrap_i32_4),
        "sum_wrap_i32_4092" => fold_i32_to_i32(rounds, 4092, sum_wrap_i32_4092),
        "sum_wrap_i32_to_i64" => fold_i32_to_i64(rounds, 8192, sum_wrap_i32_to_i64),
        "sum_wrap_i64" => fold_i64_to_i64(rounds, 8192, sum_wrap_i64),
        "sum_wrap_i64_1024" => fold_i64_to_i64(rounds, 1024, sum_wrap_i64_1024),
        "sum_wrap_i64_4092" => fold_i64_to_i64(rounds, 4092, sum_wrap_i64_4092),
        "sum_wrap_i8" => fold_i8_to_i8(rounds, 8192, sum_wrap_i8),
        "sum_wrap_i8_128" => fold_i8_to_i8(rounds, 128, sum_wrap_i8_128),
        "sum_wrap_i8_4092" => fold_i8_to_i8(rounds, 4092, sum_wrap_i8_4092),
        "sum_wrap_i8_to_i16" => fold_i8_to_i16(rounds, 8192, sum_wrap_i8_to_i16),
        "sum_wrap_i8_to_i32_1025" => fold_i8_to_i32(rounds, 1025, sum_wrap_i8_to_i32_1025),
        "sum_wrap_i8_to_i64" => fold_i8_to_i64(rounds, 8192, sum_wrap_i8_to_i64),
        "sum_wrap_u16_to_i32" => fold_u16_to_i32(rounds, 8192, sum_wrap_u16_to_i32),
        "sum_wrap_u16_to_i64_1025" => fold_u16_to_i64(rounds, 1025, sum_wrap_u16_to_i64_1025),
        "sum_wrap_u8_to_i16" => fold_u8_to_i16(rounds, 8192, sum_wrap_u8_to_i16),
        "sum_wrap_u8_to_i32_1025" => fold_u8_to_i32(rounds, 1025, sum_wrap_u8_to_i32_1025),
        "sum_wrap_u8_to_i64" => fold_u8_to_i64(rounds, 8192, sum_wrap_u8_to_i64),
        "sum_wrap_u8_to_i64_1024" => fold_u8_to_i64(rounds, 1024, sum_wrap_u8_to_i64_1024),
        "sum_wrap_u8_to_i64_1025" => fold_u8_to_i64(rounds, 1025, sum_wrap_u8_to_i64_1025),
        "tails_add_u16" => time_tails_add_u16(rounds),
        "tails_add_u32" => time_tails_add_u32(rounds),
        "tails_add_u8" => time_tails_add_u8(rounds),
        "tails_sum_u16" => time_tails_sum_u16(rounds),
        "tails_sum_u32" => time_tails_sum_u32(rounds),
        "tails_sum_u8" => time_tails_sum_u8(rounds),
        "xor_3_i16" => time_xor_3_i16(rounds),
        "xor_3_i8" => time_xor_3_i8(rounds),
        "xor_5_i16" => time_xor_5_i16(rounds),
        "xor_5_i8" => time_xor_5_i8(rounds),
        "xor_disjoint_16" => time_xor_disjoint_16(rounds),
        "xor_disjoint_4" => time_xor_disjoint_4(rounds),
        "xor_overlap_16" => time_xor_overlap_16(rounds),
        "xor_overlap_4" => time_xor_overlap_4(rounds),
        "xor_sum_disjoint_16" => time_xor_sum_disjoint_16(rounds),
        "xor_sum_disjoint_4" => time_xor_sum_disjoint_4(rounds),
        "xor_sum_overlap_16" => time_xor_sum_overlap_16(rounds),
        "xor_sum_overlap_4" => time_xor_sum_overlap_4(rounds),
        _ => std::process::exit(2),
    };
    println!("{name}\t{ps}\t{digest:016x}");
}
