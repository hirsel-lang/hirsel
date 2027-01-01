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

fn map_acosh_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i].acosh();
    }
}

fn map_asin_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i].asin();
    }
}

fn map_asinh_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i].asinh();
    }
}

fn map_atan_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i].atan();
    }
}

fn map_atanh_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i].atanh();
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

fn map_cosh_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i].cosh();
    }
}

fn map_exp_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i].exp();
    }
}

fn map_exp_m1_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i].exp_m1();
    }
}

fn map_floor_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i].floor();
    }
}

fn map_ln_1p_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i].ln_1p();
    }
}

fn map_ln_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i].ln();
    }
}

fn map_log10_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i].log10();
    }
}

fn map_logb_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i].abs().log2().floor();
    }
}

fn map_sin_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i].sin();
    }
}

fn map_sinh_f32(a: &[f32], out: &mut [f32]) {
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

fn map_tanh_f32(a: &[f32], out: &mut [f32]) {
    for i in 0..out.len() {
        out[i] = a[i].tanh();
    }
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

fn main() {
    let args: Vec<_> = std::env::args().collect();
    if args[1] == "list" {
        print!("fixed_abs_f32\t4093\nfixed_abs_f64\t4331\nfixed_acos_f32\t296\nfixed_acos_f64\t375\nfixed_acosh_f32\t142\nfixed_acosh_f64\t156\nfixed_asin_f32\t464\nfixed_asin_f64\t437\nfixed_asinh_f32\t137\nfixed_asinh_f64\t148\nfixed_atan2_f32\t122\nfixed_atan2_f64\t132\nfixed_atan_f32\t362\nfixed_atan_f64\t350\nfixed_atanh_f32\t167\nfixed_atanh_f64\t191\nfixed_cbrt_f32\t224\nfixed_cbrt_f64\t155\nfixed_ceil_f32\t5435\nfixed_ceil_f64\t9606\nfixed_copysign_f32\t3788\nfixed_copysign_f64\t3784\nfixed_cos_f32\t766\nfixed_cos_f64\t393\nfixed_cosh_f32\t212\nfixed_cosh_f64\t286\nfixed_exp10_f32\t131\nfixed_exp10_f64\t138\nfixed_exp2_f32\t788\nfixed_exp2_f64\t961\nfixed_exp_f32\t679\nfixed_exp_f64\t601\nfixed_exp_m1_f32\t248\nfixed_exp_m1_f64\t259\nfixed_fdim_f32\t2007\nfixed_fdim_f64\t2065\nfixed_floor_f32\t5043\nfixed_floor_f64\t9569\nfixed_fma_f32\t3596\nfixed_fma_f64\t5848\nfixed_fmod_f32\t666\nfixed_fmod_f64\t552\nfixed_hypot_f32\t115\nfixed_hypot_f64\t114\nfixed_ilogb_f32\t600\nfixed_ilogb_f64\t429\nfixed_ldexp_f32\t469\nfixed_ldexp_f64\t437\nfixed_ln_1p_f32\t271\nfixed_ln_1p_f64\t298\nfixed_ln_f32\t267\nfixed_ln_f64\t368\nfixed_log10_f32\t321\nfixed_log10_f64\t301\nfixed_log2_f32\t354\nfixed_log2_f64\t525\nfixed_max_f32\t2867\nfixed_max_f64\t2978\nfixed_min_f32\t2938\nfixed_min_f64\t3383\nfixed_modf_f32\t1156\nfixed_modf_f64\t1211\nfixed_nextafter_f32\t3340\nfixed_nextafter_f64\t3831\nfixed_powf_f32\t130\nfixed_powf_f64\t137\nfixed_round_even_f32\t5099\nfixed_round_even_f64\t9588\nfixed_round_f32\t5744\nfixed_round_f64\t5747\nfixed_sin_cos_f32\t475\nfixed_sin_cos_f64\t276\nfixed_sin_f32\t960\nfixed_sin_f64\t355\nfixed_sinh_f32\t296\nfixed_sinh_f64\t215\nfixed_sqrt_f32\t2382\nfixed_sqrt_f64\t1490\nfixed_tan_f32\t136\nfixed_tan_f64\t150\nfixed_tanh_f32\t123\nfixed_tanh_f64\t147\nfixed_trunc_f32\t5371\nfixed_trunc_f64\t9579\nmap_abs_f32\t531\nmap_acos_f32\t37\nmap_acosh_f32\t17\nmap_asin_f32\t57\nmap_asinh_f32\t17\nmap_atan_f32\t44\nmap_atanh_f32\t19\nmap_ceil_f32\t685\nmap_cos_f32\t93\nmap_cosh_f32\t36\nmap_exp_f32\t81\nmap_exp_m1_f32\t31\nmap_floor_f32\t652\nmap_ln_1p_f32\t33\nmap_ln_f32\t32\nmap_log10_f32\t39\nmap_logb_f32\t104\nmap_sin_f32\t118\nmap_sinh_f32\t35\nmap_sqrt_f32\t293\nmap_tan_f32\t16\nmap_tanh_f32\t14\n");
        return;
    }
    let rounds: usize = args[1].parse().unwrap();
    assert!(rounds > 0);
    let name = args[2].as_str();
    let (ps, digest) = match name {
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
        "map_abs_f32" => run_f32_to_f32(rounds, 8192, 0, map_abs_f32),
        "map_acos_f32" => run_f32_to_f32(rounds, 8192, 0, map_acos_f32),
        "map_acosh_f32" => run_f32_to_f32(rounds, 8192, 1, map_acosh_f32),
        "map_asin_f32" => run_f32_to_f32(rounds, 8192, 0, map_asin_f32),
        "map_asinh_f32" => run_f32_to_f32(rounds, 8192, 0, map_asinh_f32),
        "map_atan_f32" => run_f32_to_f32(rounds, 8192, 0, map_atan_f32),
        "map_atanh_f32" => run_f32_to_f32(rounds, 8192, 0, map_atanh_f32),
        "map_ceil_f32" => run_f32_to_f32(rounds, 8192, 0, map_ceil_f32),
        "map_cos_f32" => run_f32_to_f32(rounds, 8192, 0, map_cos_f32),
        "map_cosh_f32" => run_f32_to_f32(rounds, 8192, 0, map_cosh_f32),
        "map_exp_f32" => run_f32_to_f32(rounds, 8192, 0, map_exp_f32),
        "map_exp_m1_f32" => run_f32_to_f32(rounds, 8192, 0, map_exp_m1_f32),
        "map_floor_f32" => run_f32_to_f32(rounds, 8192, 0, map_floor_f32),
        "map_ln_1p_f32" => run_f32_to_f32(rounds, 8192, 0, map_ln_1p_f32),
        "map_ln_f32" => run_f32_to_f32(rounds, 8192, 0, map_ln_f32),
        "map_log10_f32" => run_f32_to_f32(rounds, 8192, 0, map_log10_f32),
        "map_logb_f32" => run_f32_to_f32(rounds, 8192, 0, map_logb_f32),
        "map_sin_f32" => run_f32_to_f32(rounds, 8192, 0, map_sin_f32),
        "map_sinh_f32" => run_f32_to_f32(rounds, 8192, 0, map_sinh_f32),
        "map_sqrt_f32" => run_f32_to_f32(rounds, 8192, 0, map_sqrt_f32),
        "map_tan_f32" => run_f32_to_f32(rounds, 8192, 0, map_tan_f32),
        "map_tanh_f32" => run_f32_to_f32(rounds, 8192, 0, map_tanh_f32),
        _ => std::process::exit(2),
    };
    println!("{name}\t{ps}\t{digest:016x}");
}
