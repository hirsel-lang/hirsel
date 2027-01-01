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

fn run__to_f32(rounds: usize, n: usize, _shift: u32, apply: fn(&mut [f32])) -> (u128, u64) {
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

fn run__to_f64(rounds: usize, n: usize, _shift: u32, apply: fn(&mut [f64])) -> (u128, u64) {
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

fn main() {
    let args: Vec<_> = std::env::args().collect();
    if args[1] == "list" {
        print!("angle_atan2_f64\t117\nblock2_cos_f32\t93\nblock2_sin_f32\t55\nblock4_abs_f32\t570\nblock4_acos_f32\t37\nblock4_acosh_f32\t17\nblock4_asin_f32\t41\nblock4_asinh_f32\t16\nblock4_atan2_f32\t10\nblock4_atan_f32\t45\nblock4_atanh_f32\t17\nblock4_ceil_f32\t650\nblock4_cos_f32\t54\nblock4_cosh_f32\t31\nblock4_exp_f32\t84\nblock4_exp_m1_f32\t31\nblock4_floor_f32\t652\nblock4_ln_1p_f32\t26\nblock4_ln_f32\t33\nblock4_logb_f32\t117\nblock4_sin_f32\t63\nblock4_sinh_f32\t36\nblock4_sqrt_f32\t291\nblock4_tan_f32\t16\nblock4_tanh_f32\t15\ncopy_two_i64\t1165\nfixed_abs_f32\t4189\nfixed_abs_f64\t4257\nfixed_acos_f32\t305\nfixed_acos_f64\t368\nfixed_acosh_f32\t85\nfixed_acosh_f64\t149\nfixed_asin_f32\t479\nfixed_asin_f64\t292\nfixed_asinh_f32\t139\nfixed_asinh_f64\t147\nfixed_atan2_f32\t122\nfixed_atan2_f64\t134\nfixed_atan_f32\t364\nfixed_atan_f64\t355\nfixed_atanh_f32\t163\nfixed_atanh_f64\t181\nfixed_cbrt_f32\t209\nfixed_cbrt_f64\t152\nfixed_ceil_f32\t5244\nfixed_ceil_f64\t9251\nfixed_copysign_f32\t3545\nfixed_copysign_f64\t3759\nfixed_cos_f32\t759\nfixed_cos_f64\t394\nfixed_cosh_f32\t83\nfixed_cosh_f64\t266\nfixed_exp10_f32\t132\nfixed_exp10_f64\t137\nfixed_exp2_f32\t825\nfixed_exp2_f64\t950\nfixed_exp_f32\t676\nfixed_exp_f64\t585\nfixed_exp_m1_f32\t251\nfixed_exp_m1_f64\t251\nfixed_fdim_f32\t1935\nfixed_fdim_f64\t1661\nfixed_floor_f32\t5051\nfixed_floor_f64\t9302\nfixed_fma_f32\t3405\nfixed_fma_f64\t5634\nfixed_fmod_f32\t485\nfixed_fmod_f64\t631\nfixed_hypot_f32\t115\nfixed_hypot_f64\t136\nfixed_ilogb_f32\t564\nfixed_ilogb_f64\t409\nfixed_ldexp_f32\t425\nfixed_ldexp_f64\t415\nfixed_ln_1p_f32\t270\nfixed_ln_1p_f64\t297\nfixed_ln_f32\t254\nfixed_ln_f64\t366\nfixed_log10_f32\t316\nfixed_log10_f64\t301\nfixed_log2_f32\t355\nfixed_log2_f64\t203\nfixed_max_f32\t2933\nfixed_max_f64\t2938\nfixed_min_f32\t2938\nfixed_min_f64\t3141\nfixed_modf_f32\t1273\nfixed_modf_f64\t1199\nfixed_nextafter_f32\t3319\nfixed_nextafter_f64\t4011\nfixed_powf_f32\t126\nfixed_powf_f64\t135\nfixed_round_even_f32\t5391\nfixed_round_even_f64\t9434\nfixed_round_f32\t5750\nfixed_round_f64\t5698\nfixed_sin_cos_f32\t490\nfixed_sin_cos_f64\t247\nfixed_sin_f32\t961\nfixed_sin_f64\t341\nfixed_sinh_f32\t293\nfixed_sinh_f64\t217\nfixed_sqrt_f32\t2355\nfixed_sqrt_f64\t1482\nfixed_tan_f32\t132\nfixed_tan_f64\t150\nfixed_tanh_f32\t110\nfixed_tanh_f64\t147\nfixed_trunc_f32\t5074\nfixed_trunc_f64\t9001\nindex_acos_f32\t685\nindex_acos_f64\t336\nindex_acosh_f32\t128\nindex_acosh_f64\t145\nindex_asin_f32\t983\nindex_asin_f64\t357\nindex_asinh_f32\t139\nindex_asinh_f64\t121\nindex_atan2_f32\t89\nindex_atan2_f64\t130\nindex_atan_f32\t216\nindex_atan_f64\t250\nindex_atanh_f32\t766\nindex_atanh_f64\t632\nindex_cbrt_f32\t215\nindex_cbrt_f64\t164\nindex_cos_f32\t248\nindex_cos_f64\t248\nindex_cosh_f32\t385\nindex_cosh_f64\t438\nindex_exp10_f32\t163\nindex_exp10_f64\t171\nindex_exp2_f32\t713\nindex_exp2_f64\t721\nindex_exp_f32\t522\nindex_exp_f64\t292\nindex_exp_m1_f32\t227\nindex_exp_m1_f64\t337\nindex_ln_1p_f32\t254\nindex_ln_1p_f64\t285\nindex_ln_f32\t367\nindex_ln_f64\t545\nindex_log10_f32\t293\nindex_log10_f64\t313\nindex_log2_f32\t291\nindex_log2_f64\t432\nindex_round_f32\t3415\nindex_round_f64\t3517\nindex_sin_f32\t243\nindex_sin_f64\t246\nindex_sinh_f32\t339\nindex_sinh_f64\t377\nindex_sqrt_f32\t2317\nindex_sqrt_f64\t1460\nindex_tan_f32\t97\nindex_tan_f64\t107\nindex_tanh_f32\t981\nindex_tanh_f64\t1284\nmap_abs_f32\t504\nmap_acos_f32\t36\nmap_acos_f64\t43\nmap_acosh_f32\t17\nmap_acosh_f64\t19\nmap_asin_f32\t58\nmap_asin_f64\t45\nmap_asinh_f32\t17\nmap_asinh_f64\t18\nmap_atan2_f32\t15\nmap_atan2_f64\t14\nmap_atan_f32\t44\nmap_atan_f64\t44\nmap_atanh_f32\t19\nmap_atanh_f64\t23\nmap_cbrt_f32\t27\nmap_cbrt_f64\t19\nmap_ceil_f32\t687\nmap_cos_f32\t94\nmap_cos_f64\t49\nmap_cosh_f32\t36\nmap_cosh_f64\t35\nmap_exp10_f32\t16\nmap_exp10_f64\t17\nmap_exp2_f32\t102\nmap_exp2_f64\t88\nmap_exp_f32\t81\nmap_exp_f64\t71\nmap_exp_m1_f32\t31\nmap_exp_m1_f64\t32\nmap_floor_f32\t695\nmap_hypot_f32\t14\nmap_hypot_f64\t17\nmap_ln_1p_f32\t34\nmap_ln_1p_f64\t36\nmap_ln_f32\t33\nmap_ln_f64\t45\nmap_log10_f32\t38\nmap_log10_f64\t37\nmap_log2_f32\t44\nmap_log2_f64\t62\nmap_logb_f32\t111\nmap_nextafter_f32\t472\nmap_nextafter_f64\t461\nmap_powf_f32\t15\nmap_powf_f64\t17\nmap_remainder_f32\t207\nmap_remainder_f64\t205\nmap_sin_f32\t118\nmap_sin_f64\t31\nmap_sinh_f32\t29\nmap_sinh_f64\t26\nmap_sqrt_f32\t290\nmap_tan_f32\t16\nmap_tan_f64\t18\nmap_tanh_f32\t15\nmap_tanh_f64\t17\npair_acos_f32\t14\npair_acos_f64\t16\npair_asin_f32\t25\npair_asin_f64\t19\npair_atan_f32\t17\npair_atan_f64\t19\npair_cbrt_f32\t11\npair_cbrt_f64\t8\npair_cos_f32\t34\npair_cos_f64\t20\npair_exp_f32\t33\npair_exp_f64\t15\npair_sin_f32\t41\npair_sin_f64\t17\npair_sinh_f32\t15\npair_sinh_f64\t11\npower_powf_f32\t113\npower_powf_f64\t135\nbytes_equal15_first\t2817\nbytes_equal15_last\t2813\nbytes_equal15_mid\t1699\nbytes_equal15_none\t2993\nbytes_equal16_first\t4942\nbytes_equal16_last\t4677\nbytes_equal16_mid\t4952\nbytes_equal16_none\t4668\nbytes_equal1_first\t288\nbytes_equal1_none\t266\nbytes_equal2_first\t611\nbytes_equal2_mid\t616\nbytes_equal2_none\t631\nbytes_equal31_first\t5764\nbytes_equal31_last\t4849\nbytes_equal31_mid\t4559\nbytes_equal31_none\t5431\nbytes_equal32_first\t6358\nbytes_equal32_last\t6916\nbytes_equal32_mid\t6325\nbytes_equal32_none\t6358\nbytes_equal3_first\t568\nbytes_equal3_last\t545\nbytes_equal3_mid\t563\nbytes_equal3_none\t604\nbytes_equal4_first\t1318\nbytes_equal4_last\t738\nbytes_equal4_mid\t649\nbytes_equal4_none\t682\nbytes_equal5_first\t534\nbytes_equal5_last\t536\nbytes_equal5_mid\t574\nbytes_equal5_none\t538\nbytes_equal63_first\t6898\nbytes_equal63_last\t4473\nbytes_equal63_mid\t7078\nbytes_equal63_none\t5842\nbytes_equal64_first\t6744\nbytes_equal64_last\t4731\nbytes_equal64_mid\t5086\nbytes_equal64_none\t5827\nbytes_equal6_first\t563\nbytes_equal6_last\t702\nbytes_equal6_mid\t632\nbytes_equal6_none\t717\nbytes_equal7_first\t729\nbytes_equal7_last\t819\nbytes_equal7_mid\t815\nbytes_equal7_none\t913\nbytes_equal8_first\t1237\nbytes_equal8_last\t1097\nbytes_equal8_mid\t1379\nbytes_equal8_none\t1297\nbytes_greater15_first\t1510\nbytes_greater15_last\t1648\nbytes_greater15_mid\t1653\nbytes_greater15_none\t2982\nbytes_greater16_first\t2645\nbytes_greater16_last\t2974\nbytes_greater16_mid\t2974\nbytes_greater16_none\t3003\nbytes_greater1_first\t353\nbytes_greater1_none\t333\nbytes_greater2_first\t385\nbytes_greater2_mid\t322\nbytes_greater2_none\t411\nbytes_greater31_first\t5267\nbytes_greater31_last\t5723\nbytes_greater31_mid\t5764\nbytes_greater31_none\t5644\nbytes_greater32_first\t5841\nbytes_greater32_last\t6510\nbytes_greater32_mid\t5827\nbytes_greater32_none\t5955\nbytes_greater3_first\t569\nbytes_greater3_last\t583\nbytes_greater3_mid\t475\nbytes_greater3_none\t620\nbytes_greater4_first\t776\nbytes_greater4_last\t775\nbytes_greater4_mid\t775\nbytes_greater4_none\t830\nbytes_greater5_first\t959\nbytes_greater5_last\t958\nbytes_greater5_mid\t156\nbytes_greater5_none\t1030\nbytes_greater63_first\t10175\nbytes_greater63_last\t9539\nbytes_greater63_mid\t11971\nbytes_greater63_none\t10008\nbytes_greater64_first\t12716\nbytes_greater64_last\t10661\nbytes_greater64_mid\t11909\nbytes_greater64_none\t11968\nbytes_greater6_first\t1143\nbytes_greater6_last\t1146\nbytes_greater6_mid\t1141\nbytes_greater6_none\t1164\nbytes_greater7_first\t1329\nbytes_greater7_last\t914\nbytes_greater7_mid\t777\nbytes_greater7_none\t826\nbytes_greater8_first\t589\nbytes_greater8_last\t1434\nbytes_greater8_mid\t1074\nbytes_greater8_none\t1631\nbytes_less15_first\t2479\nbytes_less15_last\t2487\nbytes_less15_mid\t2502\nbytes_less15_none\t2873\nbytes_less16_first\t1739\nbytes_less16_last\t1848\nbytes_less16_mid\t2062\nbytes_less16_none\t3154\nbytes_less1_first\t321\nbytes_less1_none\t355\nbytes_less2_first\t384\nbytes_less2_mid\t385\nbytes_less2_none\t417\nbytes_less31_first\t5750\nbytes_less31_last\t5764\nbytes_less31_mid\t5764\nbytes_less31_none\t6171\nbytes_less32_first\t6510\nbytes_less32_last\t5183\nbytes_less32_mid\t5217\nbytes_less32_none\t6510\nbytes_less3_first\t580\nbytes_less3_last\t568\nbytes_less3_mid\t545\nbytes_less3_none\t604\nbytes_less4_first\t753\nbytes_less4_last\t775\nbytes_less4_mid\t500\nbytes_less4_none\t517\nbytes_less5_first\t844\nbytes_less5_last\t806\nbytes_less5_mid\t759\nbytes_less5_none\t669\nbytes_less63_first\t7703\nbytes_less63_last\t7204\nbytes_less63_mid\t8363\nbytes_less63_none\t11684\nbytes_less64_first\t12585\nbytes_less64_last\t10948\nbytes_less64_mid\t11681\nbytes_less64_none\t12716\nbytes_less6_first\t1082\nbytes_less6_last\t1138\nbytes_less6_mid\t1092\nbytes_less6_none\t1212\nbytes_less7_first\t1257\nbytes_less7_last\t120\nbytes_less7_mid\t790\nbytes_less7_none\t869\nbytes_less8_first\t963\nbytes_less8_last\t982\nbytes_less8_mid\t1317\nbytes_less8_none\t1628\ndot_i16_i16_to_i32\t456\ndot_i16_i16_to_i32_1024\t3626\ndot_i16_i16_to_i64\t538\ndot_i16_u16_to_i32_1024\t4215\ndot_i32_i32\t365\ndot_i64_i64\t642\ndot_i8_i8_to_i32\t457\ndot_i8_i8_to_i32_1024\t3801\ndot_i8_u8_to_i32\t530\ndot_i8_u8_to_i32_1024\t4170\ndot_mul_u16_u16_to_i32_1024\t3752\ndot_u8_i8_to_i32\t517\ndot_u8_u8_to_i32\t532\ndot_wrap_i16_u16_to_i32\t714\ndot_wrap_i8_i8_to_i64\t551\ndot_wrap_i8_i8_to_i64_1024\t4596\ndot_wrap_u16_u16_to_i32\t582\ndot_wrap_u16_u16_to_i64\t817\ndot_wrap_u8_u8_to_i16\t548\ndot_wrap_u8_u8_to_i32\t630\ndot_wrap_u8_u8_to_i64\t808\ndot_wrapmul_i16_i16\t548\ndot_wrapmul_i8_i8\t574\ndot_wrapmul_i8_i8_to_i32\t573\ndot_wrapmul_i8_i8_to_i32_1024\t4278\ndot_wrapmul_i8_u8_to_i32_1024\t5755\ndot_wrapmul_u16_u16_to_i32_1024\t6329\ndot_wrapmul_u8_i8_to_i32_1024\t5751\ndot_wrapmul_u8_u8_to_i32\t641\ndot_wrapmul_u8_u8_to_i32_1000\t5110\ndot_wrapmul_u8_u8_to_i32_1024\t5018\nfind_zero_u16_first_10\t2795639\nfind_zero_u16_first_16\t2754062\nfind_zero_u16_first_256\t2835271\nfind_zero_u16_first_28\t2801905\nfind_zero_u16_first_51\t2822467\nfind_zero_u16_first_999\t2815315\nfind_zero_u16_middle_10\t863558\nfind_zero_u16_middle_16\t609496\nfind_zero_u16_middle_256\t38471\nfind_zero_u16_middle_28\t420080\nfind_zero_u16_middle_51\t253036\nfind_zero_u16_middle_999\t13080\nfind_zero_u16_none_10\t569801\nfind_zero_u16_none_16\t392095\nfind_zero_u16_none_256\t24928\nfind_zero_u16_none_28\t160948\nfind_zero_u16_none_51\t104687\nfind_zero_u16_none_999\t6126\nfind_zero_u32_first_10\t2876043\nfind_zero_u32_first_16\t2915452\nfind_zero_u32_first_256\t2919708\nfind_zero_u32_first_28\t2847380\nfind_zero_u32_first_51\t2917153\nfind_zero_u32_first_999\t2843332\nfind_zero_u32_middle_10\t876271\nfind_zero_u32_middle_16\t641890\nfind_zero_u32_middle_256\t49313\nfind_zero_u32_middle_28\t300300\nfind_zero_u32_middle_51\t252704\nfind_zero_u32_middle_999\t13149\nfind_zero_u32_none_10\t568505\nfind_zero_u32_none_16\t369822\nfind_zero_u32_none_256\t25955\nfind_zero_u32_none_28\t170068\nfind_zero_u32_none_51\t112495\nfind_zero_u32_none_999\t4381\nfind_zero_u64_first_10\t2919708\nfind_zero_u64_first_16\t2842524\nfind_zero_u64_first_256\t2919708\nfind_zero_u64_first_28\t2840909\nfind_zero_u64_first_51\t2844950\nfind_zero_u64_first_999\t2842524\nfind_zero_u64_middle_10\t761383\nfind_zero_u64_middle_16\t607497\nfind_zero_u64_middle_256\t49125\nfind_zero_u64_middle_28\t298418\nfind_zero_u64_middle_51\t237710\nfind_zero_u64_middle_999\t11031\nfind_zero_u64_none_10\t542005\nfind_zero_u64_none_16\t352311\nfind_zero_u64_none_256\t25938\nfind_zero_u64_none_28\t150820\nfind_zero_u64_none_51\t93773\nfind_zero_u64_none_999\t6687\nfind_zero_u8_first_10\t1678697\nfind_zero_u8_first_16\t1937234\nfind_zero_u8_first_256\t1999200\nfind_zero_u8_first_28\t1965409\nfind_zero_u8_first_51\t1961938\nfind_zero_u8_first_999\t1951600\nfind_zero_u8_middle_10\t719632\nfind_zero_u8_middle_16\t499151\nfind_zero_u8_middle_256\t36791\nfind_zero_u8_middle_28\t356697\nfind_zero_u8_middle_51\t168987\nfind_zero_u8_middle_999\t11696\nfind_zero_u8_none_10\t374672\nfind_zero_u8_none_16\t239739\nfind_zero_u8_none_256\t21195\nfind_zero_u8_none_28\t121065\nfind_zero_u8_none_51\t85326\nfind_zero_u8_none_999\t5847\nfirst_mismatch_u16_first_10\t694637\nfirst_mismatch_u16_first_16\t926441\nfirst_mismatch_u16_first_256\t991867\nfirst_mismatch_u16_first_28\t983768\nfirst_mismatch_u16_first_51\t933445\nfirst_mismatch_u16_first_999\t990884\nfirst_mismatch_u16_middle_10\t580720\nfirst_mismatch_u16_middle_16\t435730\nfirst_mismatch_u16_middle_256\t31718\nfirst_mismatch_u16_middle_28\t273112\nfirst_mismatch_u16_middle_51\t166934\nfirst_mismatch_u16_middle_999\t9723\nfirst_mismatch_u16_none_10\t421408\nfirst_mismatch_u16_none_16\t242154\nfirst_mismatch_u16_none_256\t20613\nfirst_mismatch_u16_none_28\t107089\nfirst_mismatch_u16_none_51\t88125\nfirst_mismatch_u16_none_999\t4119\nfirst_mismatch_u32_first_10\t952018\nfirst_mismatch_u32_first_16\t921574\nfirst_mismatch_u32_first_256\t980681\nfirst_mismatch_u32_first_28\t926698\nfirst_mismatch_u32_first_51\t981162\nfirst_mismatch_u32_first_999\t980200\nfirst_mismatch_u32_middle_10\t635647\nfirst_mismatch_u32_middle_16\t468823\nfirst_mismatch_u32_middle_256\t30749\nfirst_mismatch_u32_middle_28\t244918\nfirst_mismatch_u32_middle_51\t138550\nfirst_mismatch_u32_middle_999\t8558\nfirst_mismatch_u32_none_10\t352609\nfirst_mismatch_u32_none_16\t210155\nfirst_mismatch_u32_none_256\t16229\nfirst_mismatch_u32_none_28\t116943\nfirst_mismatch_u32_none_51\t66310\nfirst_mismatch_u32_none_999\t4053\nfirst_mismatch_u64_first_10\t1176332\nfirst_mismatch_u64_first_16\t1292491\nfirst_mismatch_u64_first_256\t1202212\nfirst_mismatch_u64_first_28\t1303611\nfirst_mismatch_u64_first_51\t1299376\nfirst_mismatch_u64_first_999\t455063\nfirst_mismatch_u64_middle_10\t444089\nfirst_mismatch_u64_middle_16\t414748\nfirst_mismatch_u64_middle_256\t39713\nfirst_mismatch_u64_middle_28\t302069\nfirst_mismatch_u64_middle_51\t185625\nfirst_mismatch_u64_middle_999\t11608\nfirst_mismatch_u64_none_10\t392311\nfirst_mismatch_u64_none_16\t282422\nfirst_mismatch_u64_none_256\t22082\nfirst_mismatch_u64_none_28\t16789\nfirst_mismatch_u64_none_51\t80790\nfirst_mismatch_u64_none_999\t5431\nfirst_mismatch_u8_first_10\t1824152\nfirst_mismatch_u8_first_16\t986680\nfirst_mismatch_u8_first_256\t979144\nfirst_mismatch_u8_first_28\t963948\nfirst_mismatch_u8_first_51\t978091\nfirst_mismatch_u8_first_999\t921404\nfirst_mismatch_u8_middle_10\t623752\nfirst_mismatch_u8_middle_16\t466266\nfirst_mismatch_u8_middle_256\t32945\nfirst_mismatch_u8_middle_28\t310945\nfirst_mismatch_u8_middle_51\t181765\nfirst_mismatch_u8_middle_999\t10840\nfirst_mismatch_u8_none_10\t366703\nfirst_mismatch_u8_none_16\t245290\nfirst_mismatch_u8_none_256\t19453\nfirst_mismatch_u8_none_28\t116637\nfirst_mismatch_u8_none_51\t69928\nfirst_mismatch_u8_none_999\t4733\nfirst_unit_product_u16_first_10\t972763\nfirst_unit_product_u16_first_16\t950751\nfirst_unit_product_u16_first_256\t1186240\nfirst_unit_product_u16_first_28\t1182872\nfirst_unit_product_u16_first_51\t1146789\nfirst_unit_product_u16_first_999\t1186099\nfirst_unit_product_u16_middle_10\t433576\nfirst_unit_product_u16_middle_16\t320297\nfirst_unit_product_u16_middle_256\t23161\nfirst_unit_product_u16_middle_28\t167884\nfirst_unit_product_u16_middle_51\t116798\nfirst_unit_product_u16_middle_999\t6441\nfirst_unit_product_u16_none_10\t266454\nfirst_unit_product_u16_none_16\t168509\nfirst_unit_product_u16_none_256\t10752\nfirst_unit_product_u16_none_28\t88599\nfirst_unit_product_u16_none_51\t54330\nfirst_unit_product_u16_none_999\t3230\nfirst_unit_product_u32_first_10\t1193745\nfirst_unit_product_u32_first_16\t905879\nfirst_unit_product_u32_first_256\t969838\nfirst_unit_product_u32_first_28\t980873\nfirst_unit_product_u32_first_51\t896539\nfirst_unit_product_u32_first_999\t964320\nfirst_unit_product_u32_middle_10\t411015\nfirst_unit_product_u32_middle_16\t282510\nfirst_unit_product_u32_middle_256\t21800\nfirst_unit_product_u32_middle_28\t186585\nfirst_unit_product_u32_middle_51\t118526\nfirst_unit_product_u32_middle_999\t6146\nfirst_unit_product_u32_none_10\t266028\nfirst_unit_product_u32_none_16\t163143\nfirst_unit_product_u32_none_256\t10526\nfirst_unit_product_u32_none_28\t86350\nfirst_unit_product_u32_none_51\t47871\nfirst_unit_product_u32_none_999\t2350\nfirst_unit_product_u64_first_10\t964878\nfirst_unit_product_u64_first_16\t979144\nfirst_unit_product_u64_first_256\t957946\nfirst_unit_product_u64_first_28\t970591\nfirst_unit_product_u64_first_51\t963577\nfirst_unit_product_u64_first_999\t960154\nfirst_unit_product_u64_middle_10\t408998\nfirst_unit_product_u64_middle_16\t287927\nfirst_unit_product_u64_middle_256\t18724\nfirst_unit_product_u64_middle_28\t187688\nfirst_unit_product_u64_middle_51\t110904\nfirst_unit_product_u64_middle_999\t6133\nfirst_unit_product_u64_none_10\t260688\nfirst_unit_product_u64_none_16\t165782\nfirst_unit_product_u64_none_256\t11469\nfirst_unit_product_u64_none_28\t85196\nfirst_unit_product_u64_none_51\t52596\nfirst_unit_product_u64_none_999\t3047\nfirst_unit_product_u8_first_10\t879662\nfirst_unit_product_u8_first_16\t979048\nfirst_unit_product_u8_first_256\t958681\nfirst_unit_product_u8_first_28\t979624\nfirst_unit_product_u8_first_51\t909174\nfirst_unit_product_u8_first_999\t980584\nfirst_unit_product_u8_middle_10\t394758\nfirst_unit_product_u8_middle_16\t306007\nfirst_unit_product_u8_middle_256\t22048\nfirst_unit_product_u8_middle_28\t187371\nfirst_unit_product_u8_middle_51\t108312\nfirst_unit_product_u8_middle_999\t6050\nfirst_unit_product_u8_none_10\t243191\nfirst_unit_product_u8_none_16\t157272\nfirst_unit_product_u8_none_256\t11418\nfirst_unit_product_u8_none_28\t84671\nfirst_unit_product_u8_none_51\t50406\nfirst_unit_product_u8_none_999\t2984\nmax_from_0_f32_1024\t2944\nmax_from_0_f32_30\t95265\nmax_from_1000_u32_256\t22385\nmax_from_100_i32_1024\t3701\nmax_from_100_u32_1024\t5775\nmax_from_neg10000000_f32\t367\nmax_from_neg1000_f32\t367\nmax_from_seed_f32\t358\nmax_from_seed_i32\t469\nmax_from_seed_i32_1024\t2877\nmax_from_seed_u32\t730\nmax_from_seed_u32_1024\t5785\nmin_from_0_f32_1024\t2862\nmin_from_1000_i32_256\t14702\nmin_from_100_i32_1024\t3836\nmin_from_100_u32_1024\t5789\nmin_from_990_f32\t358\nmin_from_neg10000000_f32\t392\nmin_from_seed_f32\t352\nmin_from_seed_i32\t481\nmin_from_seed_i32_1024\t3342\nmin_from_seed_u32\t729\nmin_from_seed_u32_1024\t5789\nscaled_add_disjoint_2\t954381\nscaled_add_disjoint_3\t843028\nscaled_add_disjoint_4\t665247\nself_scaled_add_disjoint_2\t717257\nself_scaled_add_disjoint_3\t786535\nself_scaled_add_disjoint_4\t564079\nstream_add_1_i32_4\t815129\nstream_add_1_i32_5\t805153\nstream_add_1_i64_5\t835422\nstream_add_2_i16\t595\nstream_add_2_i8\t552\nstream_add_42_i32\t637\nstream_add_42_i64_1000\t6410\nstream_add_i32\t446\nstream_add_i32_128\t34492\nstream_add_i32_200\t22978\nstream_add_i32_256\t16787\nstream_add_i32_430\t10609\nstream_add_i32_431\t9823\nstream_add_i32_8\t389772\nstream_add_i64_128\t39279\nstream_add_i64_431\t14130\nstream_add_i8_1024\t4124\nstream_and_1_i8_100\t52493\nstream_broadcast_i32\t4589\nstream_broadcast_i32_1024\t32337\nstream_broadcast_i64_1024\t19649\nstream_broadcast_i64_1025\t22223\nstream_broadcast_i8\t1458\nstream_copy_f32_400\t66845\nstream_copy_i32\t3989\nstream_copy_i32_20\t347464\nstream_copy_i64\t2035\nstream_copy_i8\t14532\nstream_copy_i8_1024\t33104\nstream_copy_i8_17\t375389\nstream_copy_i8_18\t363108\nstream_copy_i8_19\t224442\nstream_copy_i8_20\t325309\nstream_copy_i8_34\t221976\nstream_fadd_1_f64\t857\nstream_fadd_3_f32_100\t202429\nstream_fadd_f32\t2384\nstream_fadd_f32_16\t307125\nstream_fadd_f32_400\t61275\nstream_fadd_f32_431\t38605\nstream_fadd_f64\t948\nstream_fadd_f64_431\t24868\nstream_fdiv_3_f32_100\t88810\nstream_fill_0_i32\t4283\nstream_fill_0_i32_1030\t31832\nstream_fill_0_i32_15\t591541\nstream_fill_0_i64_3\t1309758\nstream_fill_0_i8\t1340\nstream_fill_0_i8_100\t75245\nstream_fill_1_i16_15\t416667\nstream_fill_1_i16_255\t74839\nstream_fill_1_i16_257\t237259\nstream_fill_1_i16_65535\t445\nstream_fill_1_i16_65537\t778\nstream_fill_1_i32_1024\t31810\nstream_fill_1_i32_16\t601540\nstream_fill_1_i32_17\t523341\nstream_fill_1_i32_7\t1022599\nstream_fill_1_i64\t2008\nstream_fill_1_i64_1024\t15355\nstream_fill_1_i8\t1453\nstream_fill_1_i8_1024\t11342\nstream_fill_1_i8_1039\t10005\nstream_fill_1_i8_64\t86041\nstream_fill_42_i32\t4268\nstream_fmul_3_f32\t3196\nstream_fmul_3_f32_100\t200401\nstream_fmul_3_f64\t913\nstream_fmul_3_f64_9\t330589\nstream_fmul_f32\t2408\nstream_fmul_f32_16\t306072\nstream_fmul_f32_400\t61425\nstream_fmul_scalar_f32_256\t97901\nstream_fpext_f32_to_f64\t482\nstream_fptrunc_f64_to_f32\t481\nstream_fsub_3_f32_100\t200401\nstream_fsub_f32_16\t292877\nstream_fsub_f32_400\t54945\nstream_iota_i16\t1453\nstream_iota_i32\t1340\nstream_iota_i32_1024\t10501\nstream_iota_i32_17\t393732\nstream_iota_i64\t1328\nstream_iota_i64_19\t341099\nstream_iota_i8\t1343\nstream_iota_i8_10015\t973\nstream_iota_i8_7\t1003915\nstream_max_f32\t119\nstream_max_f32_4096\t348\nstream_max_f64_4096\t381\nstream_max_i32\t522\nstream_max_u32\t651\nstream_min_f32\t125\nstream_min_f32_4096\t337\nstream_min_f64_4096\t383\nstream_min_i32\t516\nstream_min_u32\t617\nstream_mul_3_i32\t609\nstream_mul_i32\t521\nstream_negate_f32\t2312\nstream_negate_f32_100\t147059\nstream_or_1_i8_100\t50378\nstream_sdiv_3_i64_1024\t2845\nstream_sdiv_3_i64_1025\t2850\nstream_sdiv_3_i8_100\t36819\nstream_sdiv_i64_1024\t807\nstream_sdiv_i64_1025\t807\nstream_sdiv_i8\t109\nstream_sdiv_neg1_i64_1024\t3825\nstream_sdiv_neg1_i64_1025\t4433\nstream_sdiv_scalar_i64_1024\t811\nstream_sdiv_scalar_i64_1025\t796\nstream_sext_i16_to_i32_1024\t8536\nstream_sext_i32_to_i64\t893\nstream_sext_i8_to_i32\t1053\nstream_sitofp_i32_to_f32\t568\nstream_sitofp_i8_to_f32\t583\nstream_trunc_i64_to_i32\t1066\nstream_trunc_i64_to_i8\t1118\nstream_udiv_3_u8_100\t37467\nstream_udiv_u64_1024\t815\nstream_udiv_u8_3\t280371\nstream_uitofp_u16_to_f32\t614\nstream_uitofp_u32_to_f32\t575\nstream_uitofp_u64_to_f64_256\t17659\nstream_wrapping_add_1_i16_5\t625195\nstream_wrapping_add_1_i32_1024\t22450\nstream_wrapping_add_1_i32_16\t379939\nstream_wrapping_add_1_i32_4\t774713\nstream_wrapping_add_1_i8_100\t52002\nstream_wrapping_add_1_i8_5\t622084\nstream_wrapping_add_i16\t4982\nstream_wrapping_add_i16_32\t155860\nstream_wrapping_add_i32\t2403\nstream_wrapping_add_i32_1024\t21416\nstream_wrapping_add_i32_16\t275088\nstream_wrapping_add_i8\t622\nstream_wrapping_add_i8_64\t67089\nstream_wrapping_add_i8_7\t445593\nstream_wrapping_add_scalar_i16_1024\t13414\nstream_wrapping_add_scalar_i32_1024\t22870\nstream_wrapping_mul_3_i64_3\t746547\nstream_wrapping_mul_3_i64_7\t506227\nstream_wrapping_mul_3_i8\t931\nstream_wrapping_mul_3_i8_100\t54377\nstream_wrapping_mul_i16_32\t188822\nstream_wrapping_sub_1_i8_100\t50684\nstream_xor_1_i8_100\t52687\nstream_zext_u32_to_i64\t846\nstream_zext_u8_to_i16\t1087\nsum_f32\t369\nsum_f32_15\t265393\nsum_f32_200\t18671\nsum_f32_256\t14735\nsum_f64\t431\nsum_i16_to_i32\t676\nsum_i16_to_i64\t774\nsum_i32\t632\nsum_i32_255\t19627\nsum_i32_to_i64\t775\nsum_i64\t986\nsum_u32_to_i64\t904\nsum_u8_to_i32\t685\nsum_u8_to_i64\t1164\nsum_wrap_i16\t16062\nsum_wrap_i16_4092\t19708\nsum_wrap_i16_to_i32\t1110\nsum_wrap_i32\t7927\nsum_wrap_i32_256\t194341\nsum_wrap_i32_257\t192626\nsum_wrap_i32_32\t594106\nsum_wrap_i32_4\t1072501\nsum_wrap_i32_4092\t14291\nsum_wrap_i32_to_i64\t1116\nsum_wrap_i64\t4015\nsum_wrap_i64_1024\t12833\nsum_wrap_i64_4092\t8092\nsum_wrap_i8\t1119\nsum_wrap_i8_128\t35479\nsum_wrap_i8_4092\t2220\nsum_wrap_i8_to_i16\t1160\nsum_wrap_i8_to_i32_1025\t8893\nsum_wrap_i8_to_i64\t1064\nsum_wrap_u16_to_i32\t957\nsum_wrap_u16_to_i64_1025\t7712\nsum_wrap_u8_to_i16\t925\nsum_wrap_u8_to_i32_1025\t8254\nsum_wrap_u8_to_i64\t2872\nsum_wrap_u8_to_i64_1024\t22764\nsum_wrap_u8_to_i64_1025\t20241\nxor_disjoint_16\t395319\nxor_disjoint_4\t841751\nxor_overlap_16\t237012\nxor_overlap_4\t1206564\nxor_sum_disjoint_16\t197597\nxor_sum_disjoint_4\t661376\nxor_sum_overlap_16\t161374\nxor_sum_overlap_4\t711035\n");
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
        "index_acos_f32" => run__to_f32(rounds, 1000, 0, index_acos_f32),
        "index_acos_f64" => run__to_f64(rounds, 1000, 0, index_acos_f64),
        "index_acosh_f32" => run__to_f32(rounds, 1000, 1, index_acosh_f32),
        "index_acosh_f64" => run__to_f64(rounds, 1000, 1, index_acosh_f64),
        "index_asin_f32" => run__to_f32(rounds, 1000, 0, index_asin_f32),
        "index_asin_f64" => run__to_f64(rounds, 1000, 0, index_asin_f64),
        "index_asinh_f32" => run__to_f32(rounds, 1000, 0, index_asinh_f32),
        "index_asinh_f64" => run__to_f64(rounds, 1000, 0, index_asinh_f64),
        "index_atan2_f32" => run__to_f32(rounds, 1000, 0, index_atan2_f32),
        "index_atan2_f64" => run__to_f64(rounds, 1000, 0, index_atan2_f64),
        "index_atan_f32" => run__to_f32(rounds, 1000, 0, index_atan_f32),
        "index_atan_f64" => run__to_f64(rounds, 1000, 0, index_atan_f64),
        "index_atanh_f32" => run__to_f32(rounds, 1000, 0, index_atanh_f32),
        "index_atanh_f64" => run__to_f64(rounds, 1000, 0, index_atanh_f64),
        "index_cbrt_f32" => run__to_f32(rounds, 1000, 0, index_cbrt_f32),
        "index_cbrt_f64" => run__to_f64(rounds, 1000, 0, index_cbrt_f64),
        "index_cos_f32" => run__to_f32(rounds, 1000, 0, index_cos_f32),
        "index_cos_f64" => run__to_f64(rounds, 1000, 0, index_cos_f64),
        "index_cosh_f32" => run__to_f32(rounds, 1000, 0, index_cosh_f32),
        "index_cosh_f64" => run__to_f64(rounds, 1000, 0, index_cosh_f64),
        "index_exp10_f32" => run__to_f32(rounds, 1000, 0, index_exp10_f32),
        "index_exp10_f64" => run__to_f64(rounds, 1000, 0, index_exp10_f64),
        "index_exp2_f32" => run__to_f32(rounds, 1000, 0, index_exp2_f32),
        "index_exp2_f64" => run__to_f64(rounds, 1000, 0, index_exp2_f64),
        "index_exp_f32" => run__to_f32(rounds, 1000, 0, index_exp_f32),
        "index_exp_f64" => run__to_f64(rounds, 1000, 0, index_exp_f64),
        "index_exp_m1_f32" => run__to_f32(rounds, 1000, 0, index_exp_m1_f32),
        "index_exp_m1_f64" => run__to_f64(rounds, 1000, 0, index_exp_m1_f64),
        "index_ln_1p_f32" => run__to_f32(rounds, 1000, 0, index_ln_1p_f32),
        "index_ln_1p_f64" => run__to_f64(rounds, 1000, 0, index_ln_1p_f64),
        "index_ln_f32" => run__to_f32(rounds, 1000, 0, index_ln_f32),
        "index_ln_f64" => run__to_f64(rounds, 1000, 0, index_ln_f64),
        "index_log10_f32" => run__to_f32(rounds, 1000, 0, index_log10_f32),
        "index_log10_f64" => run__to_f64(rounds, 1000, 0, index_log10_f64),
        "index_log2_f32" => run__to_f32(rounds, 1000, 0, index_log2_f32),
        "index_log2_f64" => run__to_f64(rounds, 1000, 0, index_log2_f64),
        "index_round_f32" => run__to_f32(rounds, 1000, 0, index_round_f32),
        "index_round_f64" => run__to_f64(rounds, 1000, 0, index_round_f64),
        "index_sin_f32" => run__to_f32(rounds, 1000, 0, index_sin_f32),
        "index_sin_f64" => run__to_f64(rounds, 1000, 0, index_sin_f64),
        "index_sinh_f32" => run__to_f32(rounds, 1000, 0, index_sinh_f32),
        "index_sinh_f64" => run__to_f64(rounds, 1000, 0, index_sinh_f64),
        "index_sqrt_f32" => run__to_f32(rounds, 1000, 0, index_sqrt_f32),
        "index_sqrt_f64" => run__to_f64(rounds, 1000, 0, index_sqrt_f64),
        "index_tan_f32" => run__to_f32(rounds, 1000, 0, index_tan_f32),
        "index_tan_f64" => run__to_f64(rounds, 1000, 0, index_tan_f64),
        "index_tanh_f32" => run__to_f32(rounds, 1000, 0, index_tanh_f32),
        "index_tanh_f64" => run__to_f64(rounds, 1000, 0, index_tanh_f64),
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
        "scaled_add_disjoint_2" => time_scaled_add_disjoint_2(rounds),
        "scaled_add_disjoint_3" => time_scaled_add_disjoint_3(rounds),
        "scaled_add_disjoint_4" => time_scaled_add_disjoint_4(rounds),
        "self_scaled_add_disjoint_2" => time_self_scaled_add_disjoint_2(rounds),
        "self_scaled_add_disjoint_3" => time_self_scaled_add_disjoint_3(rounds),
        "self_scaled_add_disjoint_4" => time_self_scaled_add_disjoint_4(rounds),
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
