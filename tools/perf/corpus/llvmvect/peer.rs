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

fn main() {
    let args: Vec<_> = std::env::args().collect();
    if args[1] == "list" {
        print!("angle_atan2_f64\t117\nblock2_cos_f32\t93\nblock2_sin_f32\t55\nblock4_abs_f32\t570\nblock4_acos_f32\t37\nblock4_acosh_f32\t17\nblock4_asin_f32\t41\nblock4_asinh_f32\t16\nblock4_atan2_f32\t10\nblock4_atan_f32\t45\nblock4_atanh_f32\t17\nblock4_ceil_f32\t650\nblock4_cos_f32\t54\nblock4_cosh_f32\t31\nblock4_exp_f32\t84\nblock4_exp_m1_f32\t31\nblock4_floor_f32\t652\nblock4_ln_1p_f32\t26\nblock4_ln_f32\t33\nblock4_logb_f32\t117\nblock4_sin_f32\t63\nblock4_sinh_f32\t36\nblock4_sqrt_f32\t291\nblock4_tan_f32\t16\nblock4_tanh_f32\t15\ncopy_two_i64\t1165\nfixed_abs_f32\t4189\nfixed_abs_f64\t4257\nfixed_acos_f32\t305\nfixed_acos_f64\t368\nfixed_acosh_f32\t85\nfixed_acosh_f64\t149\nfixed_asin_f32\t479\nfixed_asin_f64\t292\nfixed_asinh_f32\t139\nfixed_asinh_f64\t147\nfixed_atan2_f32\t122\nfixed_atan2_f64\t134\nfixed_atan_f32\t364\nfixed_atan_f64\t355\nfixed_atanh_f32\t163\nfixed_atanh_f64\t181\nfixed_cbrt_f32\t209\nfixed_cbrt_f64\t152\nfixed_ceil_f32\t5244\nfixed_ceil_f64\t9251\nfixed_copysign_f32\t3545\nfixed_copysign_f64\t3759\nfixed_cos_f32\t759\nfixed_cos_f64\t394\nfixed_cosh_f32\t83\nfixed_cosh_f64\t266\nfixed_exp10_f32\t132\nfixed_exp10_f64\t137\nfixed_exp2_f32\t825\nfixed_exp2_f64\t950\nfixed_exp_f32\t676\nfixed_exp_f64\t585\nfixed_exp_m1_f32\t251\nfixed_exp_m1_f64\t251\nfixed_fdim_f32\t1935\nfixed_fdim_f64\t1661\nfixed_floor_f32\t5051\nfixed_floor_f64\t9302\nfixed_fma_f32\t3405\nfixed_fma_f64\t5634\nfixed_fmod_f32\t485\nfixed_fmod_f64\t631\nfixed_hypot_f32\t115\nfixed_hypot_f64\t136\nfixed_ilogb_f32\t564\nfixed_ilogb_f64\t409\nfixed_ldexp_f32\t425\nfixed_ldexp_f64\t415\nfixed_ln_1p_f32\t270\nfixed_ln_1p_f64\t297\nfixed_ln_f32\t254\nfixed_ln_f64\t366\nfixed_log10_f32\t316\nfixed_log10_f64\t301\nfixed_log2_f32\t355\nfixed_log2_f64\t203\nfixed_max_f32\t2933\nfixed_max_f64\t2938\nfixed_min_f32\t2938\nfixed_min_f64\t3141\nfixed_modf_f32\t1273\nfixed_modf_f64\t1199\nfixed_nextafter_f32\t3319\nfixed_nextafter_f64\t4011\nfixed_powf_f32\t126\nfixed_powf_f64\t135\nfixed_round_even_f32\t5391\nfixed_round_even_f64\t9434\nfixed_round_f32\t5750\nfixed_round_f64\t5698\nfixed_sin_cos_f32\t490\nfixed_sin_cos_f64\t247\nfixed_sin_f32\t961\nfixed_sin_f64\t341\nfixed_sinh_f32\t293\nfixed_sinh_f64\t217\nfixed_sqrt_f32\t2355\nfixed_sqrt_f64\t1482\nfixed_tan_f32\t132\nfixed_tan_f64\t150\nfixed_tanh_f32\t110\nfixed_tanh_f64\t147\nfixed_trunc_f32\t5074\nfixed_trunc_f64\t9001\nindex_acos_f32\t685\nindex_acos_f64\t336\nindex_acosh_f32\t128\nindex_acosh_f64\t145\nindex_asin_f32\t983\nindex_asin_f64\t357\nindex_asinh_f32\t139\nindex_asinh_f64\t121\nindex_atan2_f32\t89\nindex_atan2_f64\t130\nindex_atan_f32\t216\nindex_atan_f64\t250\nindex_atanh_f32\t766\nindex_atanh_f64\t632\nindex_cbrt_f32\t215\nindex_cbrt_f64\t164\nindex_cos_f32\t248\nindex_cos_f64\t248\nindex_cosh_f32\t385\nindex_cosh_f64\t438\nindex_exp10_f32\t163\nindex_exp10_f64\t171\nindex_exp2_f32\t713\nindex_exp2_f64\t721\nindex_exp_f32\t522\nindex_exp_f64\t292\nindex_exp_m1_f32\t227\nindex_exp_m1_f64\t337\nindex_ln_1p_f32\t254\nindex_ln_1p_f64\t285\nindex_ln_f32\t367\nindex_ln_f64\t545\nindex_log10_f32\t293\nindex_log10_f64\t313\nindex_log2_f32\t291\nindex_log2_f64\t432\nindex_round_f32\t3415\nindex_round_f64\t3517\nindex_sin_f32\t243\nindex_sin_f64\t246\nindex_sinh_f32\t339\nindex_sinh_f64\t377\nindex_sqrt_f32\t2317\nindex_sqrt_f64\t1460\nindex_tan_f32\t97\nindex_tan_f64\t107\nindex_tanh_f32\t981\nindex_tanh_f64\t1284\nmap_abs_f32\t504\nmap_acos_f32\t36\nmap_acos_f64\t43\nmap_acosh_f32\t17\nmap_acosh_f64\t19\nmap_asin_f32\t58\nmap_asin_f64\t45\nmap_asinh_f32\t17\nmap_asinh_f64\t18\nmap_atan2_f32\t15\nmap_atan2_f64\t14\nmap_atan_f32\t44\nmap_atan_f64\t44\nmap_atanh_f32\t19\nmap_atanh_f64\t23\nmap_cbrt_f32\t27\nmap_cbrt_f64\t19\nmap_ceil_f32\t687\nmap_cos_f32\t94\nmap_cos_f64\t49\nmap_cosh_f32\t36\nmap_cosh_f64\t35\nmap_exp10_f32\t16\nmap_exp10_f64\t17\nmap_exp2_f32\t102\nmap_exp2_f64\t88\nmap_exp_f32\t81\nmap_exp_f64\t71\nmap_exp_m1_f32\t31\nmap_exp_m1_f64\t32\nmap_floor_f32\t695\nmap_hypot_f32\t14\nmap_hypot_f64\t17\nmap_ln_1p_f32\t34\nmap_ln_1p_f64\t36\nmap_ln_f32\t33\nmap_ln_f64\t45\nmap_log10_f32\t38\nmap_log10_f64\t37\nmap_log2_f32\t44\nmap_log2_f64\t62\nmap_logb_f32\t111\nmap_nextafter_f32\t472\nmap_nextafter_f64\t461\nmap_powf_f32\t15\nmap_powf_f64\t17\nmap_remainder_f32\t207\nmap_remainder_f64\t205\nmap_sin_f32\t118\nmap_sin_f64\t31\nmap_sinh_f32\t29\nmap_sinh_f64\t26\nmap_sqrt_f32\t290\nmap_tan_f32\t16\nmap_tan_f64\t18\nmap_tanh_f32\t15\nmap_tanh_f64\t17\npair_acos_f32\t14\npair_acos_f64\t16\npair_asin_f32\t25\npair_asin_f64\t19\npair_atan_f32\t17\npair_atan_f64\t19\npair_cbrt_f32\t11\npair_cbrt_f64\t8\npair_cos_f32\t34\npair_cos_f64\t20\npair_exp_f32\t33\npair_exp_f64\t15\npair_sin_f32\t41\npair_sin_f64\t17\npair_sinh_f32\t15\npair_sinh_f64\t11\npower_powf_f32\t113\npower_powf_f64\t135\n");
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
        _ => std::process::exit(2),
    };
    println!("{name}\t{ps}\t{digest:016x}");
}
