fn multiply(a: F, b: F) -> F {
    a * b
}

fn increment(x: &mut [F], y: &[F], n: usize) {
    for i in 0..n {
        x[i] = y[i] + 1.0
    }
}

fn odd_neighbor(x: &mut [F], y: &[F], n: usize) {
    for i in 0..n / 2 {
        let j = 2 * i;
        x[j + 1] = x[j] + y[j + 1]
    }
}

fn even_polynomial(x: &mut [F], y: &[F], z: &[F], u: &[F], n: usize) {
    for i in 0..n / 2 {
        let p = y[i];
        let q = z[i];
        let r = u[i];
        x[2 * i] = p * q + r * q + p * p + r * q + r * p
    }
}

fn shift_backward(x: &mut [F], y: &[F], n: usize) {
    for i in 0..n - 1 {
        let j = n - i - 1;
        x[j] = x[j - 1] + y[j - 1]
    }
}

fn reverse_increment(x: &mut [F], y: &[F], n: usize) {
    for i in 0..n {
        let j = n - 1 - i;
        x[j] = y[j] + 1.0
    }
}

fn head_bias(x: &mut [F], y: &[F], n: usize) {
    for i in 1..n {
        x[i] = x[0] + y[i]
    }
}

fn middle_bias(x: &mut [F], y: &[F], n: usize) {
    for i in 0..n {
        x[i] = x[n / 2] + y[i]
    }
}

fn mirror_lower(x: &mut [F], y: &[F], m: usize) {
    for i in 0..m {
        for j in 0..i {
            x[i * m + j] = x[j * m + i] + y[i * m + j]
        }
    }
}

fn triangular_update(x: &mut [F], y: &[F], m: usize) {
    for i in 0..m {
        for j in i + 1..m {
            x[j] -= y[i * m + j] * x[i]
        }
    }
}

fn transpose_scale(x: &mut [F], y: &[F], z: &[F], m: usize) {
    for i in 0..m {
        for j in 0..m {
            let k = i * m + j;
            x[k] = x[k] * z[j * m + i] + y[k]
        }
    }
}

fn adjacent_five(x: &mut [F], n: usize) {
    for i in 0..n / 5 - 1 {
        let k = 5 * i;
        x[k] = x[k + 1] * x[k];
        x[k + 1] = x[k + 2] * x[k + 1];
        x[k + 2] = x[k + 3] * x[k + 2];
        x[k + 3] = x[k + 4] * x[k + 3];
        x[k + 4] = x[k + 5] * x[k + 4]
    }
}

fn triangular_convolution(x: &mut [F], y: &[F], m: usize) {
    for i in 1..m {
        for j in 0..i {
            x[i] += y[j * m + i] * x[i - 1 - j]
        }
    }
}

fn diagonal_prefix(x: &mut [F], y: &[F], m: usize) {
    for i in 1..m {
        for j in 1..m {
            let k = i * m + j;
            x[k] = x[k - m - 1] + y[k]
        }
    }
}

fn row_prefix(x: &mut [F], y: &[F], m: usize) {
    for i in 1..m {
        for j in 0..m {
            let k = i * m + j;
            x[k] = x[k - m] + y[k]
        }
    }
}

fn lookahead_add(x: &mut [F], y: &[F], n: usize) {
    for i in 0..n - 1 {
        x[i] = x[i + 1] + y[i]
    }
}

fn reverse_accumulate(x: &mut [F], y: &[F], n: usize) {
    for i in 0..n {
        x[i] += y[n - 1 - i]
    }
}

fn expand_positive(x: &mut [F], y: &[F], z: &[F], u: &[F], v: &[F], n: usize) {
    let mut cursor = 0usize;
    for i in 0..n / 2 {
        x[cursor] = y[i] + u[i] * v[i];
        cursor += 1;
        if z[i] > 0.0 {
            x[cursor] = z[i] + u[i] * v[i];
            cursor += 1
        }
    }
}

fn choose_addend(x: &mut [F], y: &[F], z: &[F], u: &[F], v: &[F], n: usize) {
    for i in 0..n {
        let base = if y[i] > 0.0 { y[i] } else { z[i] };
        x[i] = base + u[i] * v[i]
    }
}

fn flatten_mix(x: &mut [F], y: &[F], z: &[F], u: &[F], m: usize) {
    let mut cursor = 0usize;
    for i in 0..m {
        for j in 0..m {
            let k = i * m + j;
            x[cursor] = y[k] + z[k] * u[k];
            cursor += 1
        }
    }
}

fn column_weighted_scan(x: &mut [F], y: &[F], z: &[F], m: usize) {
    let mut cursor = 0usize;
    for i in 0..m {
        for j in 1..m {
            let k = j * m + i;
            x[k] = x[k - m] + y[cursor] * z[k];
            cursor += 1
        }
        cursor += 1
    }
}

fn paired_mix(x: &mut [F], y: &[F], z: &[F], u: &[F], v: &[F], n: usize) {
    for i in 0..n / 2 {
        x[2 * i] = y[i] + z[i] * u[i];
        x[2 * i + 1] = y[i] + u[i] * v[i]
    }
}

fn decimate_update(x: &mut [F], y: &mut [F], z: &[F], u: &[F], n: usize) {
    for i in 0..n / 2 {
        let k = i * 2;
        x[i] = y[k] - u[i];
        y[k] = x[i] + z[k]
    }
}

fn shifted_row(x: &mut [F], y: &[F], z: &[F], m: usize) {
    for i in 1..m {
        x[i] = x[m + i - 1] + y[i] * z[1]
    }
}

fn packed_triangle(x: &mut [F], y: &[F], m: usize) {
    for i in 0..m {
        let mut pos = i * (i + 1) / 2 + i;
        for j in i..m {
            x[pos] += y[j * m + i];
            pos += j + 1
        }
    }
}

fn product_accumulate(x: &mut [F], y: &mut [F], z: &[F], u: &[F], v: &[F], n: usize) {
    for i in 0..n {
        y[i] = u[i] * v[i];
        x[i] += multiply(y[i], z[i])
    }
}

fn branch_carry(x: &mut [F], y: &[F], z: &mut [F], u: &[F], v: &[F], n: usize) {
    for i in 0..n - 1 {
        if y[i] < 0.0 {
            z[i + 1] = x[i] + u[i] * u[i]
        } else {
            x[i] = z[i] + u[i] * v[i]
        }
    }
}

fn split_store(x: &mut [F], y: &mut [F], z: &[F], u: &[F], v: &[F], n: usize) {
    for i in 0..n - 1 {
        if z[i] < 0.0 {
            y[i] = x[i] + u[i] * u[i]
        } else {
            x[i] = z[i] + u[i] * v[i]
        }
    }
}

fn lookahead_mix(x: &mut [F], y: &[F], z: &[F], n: usize) {
    for i in 0..n - 1 {
        x[i] = x[i + 1] + y[i] * z[i]
    }
}

fn strided_add(x: &mut [F], y: &[F], n: usize, step: usize) {
    for i in 0..n {
        x[i * step] += y[i]
    }
}

fn stepped_add(x: &mut [F], y: &[F], n: usize, step: usize) {
    for i in 0..n {
        x[i * step] += y[i * step]
    }
}

fn half_shift(x: &mut [F], y: &[F], n: usize) {
    for i in 0..n / 2 {
        x[i + n / 2] = x[i] + y[i]
    }
}

fn stepped_lookahead(x: &mut [F], y: &[F], n: usize, step: usize) {
    for i in 0..n - 1 {
        let j = i * step;
        x[j] = x[j + step] + y[j]
    }
}

fn sliding_convolution(x: &mut [F], y: &[F], z: &[F], n: usize) {
    for i in 0..n / 2 {
        for j in 0..n / 2 {
            x[j] += y[j + n / 2 - 1 - i] * z[i]
        }
    }
}

fn opposite_neighbors(x: &mut [F], y: &mut [F], z: &[F], u: &[F], v: &[F], n: usize) {
    for i in 1..n - 1 {
        x[i] = y[i - 1] + z[i] * u[i];
        y[i] = y[i + 1] - v[i] * u[i]
    }
}

fn scale_lookahead(x: &mut [F], y: &mut [F], z: &[F], u: &[F], n: usize) {
    for i in 0..n - 1 {
        x[i] *= z[i];
        y[i] += x[i + 1] * u[i]
    }
}

fn crossing_neighbors(x: &mut [F], y: &mut [F], z: &[F], u: &[F], n: usize) {
    for i in 1..n - 1 {
        x[i] = y[i - 1] + z[i];
        y[i] = x[i + 1] * u[i]
    }
}

fn update_scan(x: &mut [F], y: &mut [F], z: &[F], u: &[F], n: usize) {
    for i in 1..n {
        x[i] += z[i] * u[i];
        y[i] = y[i - 1] + x[i] + u[i]
    }
}

fn lag_four(x: &mut [F], y: &[F], n: usize) {
    for i in 4..n {
        x[i] = x[i - 4] + y[i]
    }
}

fn square_carry(x: &mut [F], y: &[F], z: &[F], u: &mut [F], n: usize) {
    for i in 1..n {
        x[i] += y[i] * z[i];
        u[i] = u[i - 1] * u[i - 1];
        x[i] -= y[i] * z[i]
    }
}

fn column_prefix(x: &mut [F], y: &[F], m: usize) {
    for i in 0..m {
        for j in 1..m {
            let k = j * m + i;
            x[k] = x[k - m] + y[k]
        }
    }
}

fn triangular_square(x: &mut [F], y: &[F], m: usize) {
    for i in 1..m {
        for j in 1..i + 1 {
            let k = i * m + j;
            x[k] = x[k - 1] * x[k - 1] + y[k]
        }
    }
}

fn lower_sum(x: &mut [F], y: &[F], z: &[F], m: usize) {
    for i in 0..m {
        for j in i..m {
            let k = j * m + i;
            x[k] = y[k] + z[k]
        }
    }
}

fn orthogonal_scans(x: &mut [F], y: &mut [F], z: &[F], m: usize) {
    for i in 1..m {
        for j in 1..m {
            let k = j * m + i;
            x[k] = x[k - m] + z[k]
        }
        for j in 1..m {
            let k = j * m + i;
            y[k] = y[k - 1] + z[k]
        }
    }
}

fn transposed_scans(x: &mut [F], y: &mut [F], z: &[F], m: usize) {
    for i in 1..m {
        for j in 1..m {
            let k = j * m + i;
            x[k] = x[k - m] + z[k]
        }
        for j in 1..m {
            let k = i * m + j;
            y[k] = y[k - m] + z[k]
        }
    }
}

fn weighted_columns(x: &mut [F], y: &mut [F], z: &[F], u: &[F], v: &[F], m: usize) {
    for i in 0..m {
        x[i] += z[i] * u[i];
        for j in 1..m {
            let k = j * m + i;
            y[k] = y[k - m] + v[k] * x[i]
        }
    }
}

fn product_neighbors(x: &mut [F], y: &mut [F], z: &[F], u: &[F], n: usize) {
    for i in 0..n - 1 {
        x[i] = y[i] * z[i] * u[i];
        y[i] = x[i] * x[i + 1] * u[i]
    }
}

fn biased_prefix(x: &mut [F], y: &[F], z: &[F], u: &[F], n: usize) {
    for i in 1..n {
        x[i] = x[i - 1] + 1.0 + 2.0 + y[i] + z[i] + u[i]
    }
}

fn twice_updated(x: &mut [F], y: &mut [F], z: &[F], u: &[F], v: &[F], n: usize) {
    for i in 0..n - 1 {
        let base = y[i] + z[i] * u[i];
        y[i] = base + u[i] * v[i];
        x[i] = y[i] + x[i + 1] * u[i]
    }
}

fn overwrite_next(x: &mut [F], y: &mut [F], z: &[F], u: &[F], n: usize) {
    for i in 0..n - 1 {
        x[i] = y[i] + z[i] * u[i];
        y[i] = z[i] + y[i];
        x[i + 1] = y[i] + x[i + 1] * u[i]
    }
}

fn quadratic_neighbors(x: &mut [F], y: &[F], z: &[F], u: &mut [F], n: usize) {
    for i in 0..n - 1 {
        let a = y[i];
        let b = z[i];
        x[i] = a + b * b + a * a + b;
        u[i] = x[i] + x[i + 1]
    }
}

fn overlapping_pair(x: &mut [F], y: &[F], z: &[F], v: &[F], n: usize) {
    for i in 0..n - 1 {
        x[i + 1] = y[i] + v[i];
        x[i] = y[i] + z[i]
    }
}

fn squared_mix(x: &mut [F], y: &[F], z: &[F], u: &[F], n: usize) {
    for i in 0..n {
        let gain = y[i] + z[i] * u[i];
        x[i] = gain * gain
    }
}

fn replace_scale(x: &mut [F], y: &mut [F], z: &[F], u: &[F], v: &[F], n: usize) {
    for i in 0..n {
        let gain = y[i] + z[i];
        y[i] = x[i] + u[i];
        x[i] = gain * v[i]
    }
}

fn delayed_scale(x: &mut [F], y: &mut [F], z: &[F], u: &[F], v: &[F], n: usize) {
    let mut gain: F = 0.0;
    for i in 0..n {
        x[i] = gain * v[i];
        gain = y[i] + z[i];
        y[i] = x[i] + u[i]
    }
}

fn delayed_product(x: &mut [F], y: &mut [F], z: &[F], u: &mut [F], v: &[F], n: usize) {
    for i in 0..n - 1 {
        x[i + 1] = y[i] + z[i];
        y[i] = z[i] * v[i];
        u[i] = x[i] * v[i]
    }
}

fn adjacent_products(x: &mut [F], y: &[F], z: &[F], n: usize) {
    let mut prev: F = 0.0;
    for i in 0..n {
        let next = y[i] * z[i];
        x[i] = next + prev;
        prev = next
    }
}

fn masked_difference(x: &mut [F], y: &[F], z: &mut [F], u: &[F], n: usize) {
    for i in 0..n {
        if x[i] > y[i] {
            let diff = x[i] - y[i] * u[i];
            z[i] += diff;
            x[i] = diff
        }
    }
}

fn rolling_pair(x: &mut [F], y: &[F], n: usize) {
    let mut prev = y[n - 1];
    for i in 0..n {
        let value = y[i];
        x[i] = (value + prev) * 0.5;
        prev = value
    }
}

fn rolling_triple(x: &mut [F], y: &[F], n: usize) {
    let mut prev = y[n - 1];
    let mut older = y[n - 2];
    for i in 0..n {
        let value = y[i];
        x[i] = (value + prev + older) * 0.333;
        older = prev;
        prev = value
    }
}

fn alternating_column(x: &mut [F], y: &[F], z: &mut [F], u: &[F], m: usize) {
    for i in 0..m {
        for j in 1..m {
            x[j] = 1.0 - x[j - 1];
            let k = j * m + i;
            z[k] = x[j] + y[k] * u[j]
        }
    }
}

fn last_row_carry(x: &mut [F], y: &mut [F], z: &[F], m: usize) {
    for i in 1..m {
        for j in 0..m {
            let k = j * m + i;
            x[i] = y[k] - x[i - 1];
            y[k] = x[i] + z[k]
        }
    }
}

fn held_square(x: &[F], y: &mut [F], z: &[F], u: &[F], v: &mut [F], w: &[F], n: usize) {
    let mut weight: F = 0.0;
    for i in 0..n {
        if x[i] > 0.0 {
            weight = u[i] * u[i]
        };
        y[i] = weight * z[i] + u[i];
        v[i] = (weight + 1.0) * w[i]
    }
}

fn shifted_product(x: &mut [F], y: &[F], z: &mut [F], u: &[F], n: usize) {
    for i in 1..n {
        let total = x[i] + y[i];
        x[i] = total + z[i - 1];
        z[i] *= u[i]
    }
}

fn positive_mix(x: &mut [F], y: &[F], z: &[F], n: usize) {
    for i in 0..n {
        if y[i] > 0.0 {
            x[i] += y[i] * z[i]
        }
    }
}

fn masked_pair(x: &mut [F], y: &mut [F], z: &[F], u: &[F], v: &[F], n: usize) {
    for i in 0..n {
        if v[i] >= 0.125 {
            x[i] += z[i] * u[i];
            y[i] += z[i] * z[i]
        }
    }
}

fn conditional_product(x: &mut [F], y: &mut [F], z: &mut [F], u: &[F], v: &[F], n: usize) {
    for i in 0..n {
        let term = u[i] * v[i];
        x[i] += term;
        if x[i] < 0.0 {
            y[i] += term
        };
        z[i] += x[i] * u[i]
    }
}

fn conditional_replace(x: &mut [F], y: &mut [F], z: &[F], u: &[F], v: &[F], n: usize) {
    for i in 0..n {
        x[i] = z[i] + v[i] * u[i];
        if x[i] > 0.0 {
            y[i] = x[i] + y[i]
        } else {
            x[i] = u[i] * v[i]
        }
    }
}

fn guarded_column(x: &mut [F], y: &[F], z: &[F], m: usize) {
    for i in 0..m {
        if x[i] > 0.0 {
            for j in 1..m {
                let k = j * m + i;
                x[k] = x[k - m] + y[k] * z[k]
            }
        }
    }
}

fn column_and_tail(
    x: &mut [F],
    y: &[F],
    z: &[F],
    u: &mut [F],
    v: &[F],
    w: &[F],
    q: &[F],
    m: usize,
) {
    for i in 0..m {
        for j in 0..m {
            let k = j * m + i;
            x[k] += y[k] * z[k]
        }
        u[i] = v[i] + w[i] * q[i]
    }
}

fn half_coefficient(x: &mut [F], y: &[F], z: &[F], u: &[F], n: usize) {
    for i in 0..n {
        if i + 1 < n / 2 {
            x[i] += y[i] * z[i]
        } else {
            x[i] += y[i] * u[i]
        }
    }
}

fn conditional_carry(x: &mut [F], y: &mut [F], z: &[F], u: &[F], v: &[F], n: usize) {
    for i in 0..n - 1 {
        if x[i] < 0.0 {
            if y[i] < 0.0 {
                x[i] += z[i] * u[i]
            };
            y[i + 1] = z[i] + u[i] * v[i]
        }
    }
}

fn alternate_negate(x: &mut [F], y: &mut [F], z: &mut [F], u: &[F], v: &[F], n: usize) {
    for i in 0..n {
        if x[i] > 0.0 {
            z[i] = -z[i] + u[i] * v[i]
        } else {
            y[i] = -y[i] + u[i] * v[i]
        };
        x[i] = y[i] + z[i] * u[i]
    }
}

fn nested_negate(x: &mut [F], y: &mut [F], z: &mut [F], u: &[F], v: &[F], n: usize) {
    for i in 0..n {
        if x[i] > 0.0 {
            z[i] = -z[i] + v[i] * v[i]
        } else {
            y[i] = -y[i] + u[i] * u[i];
            if y[i] > x[i] {
                z[i] += u[i] * v[i]
            }
        };
        x[i] = y[i] + z[i] * u[i]
    }
}

fn negative_mix(x: &[F], y: &[F], z: &mut [F], u: &[F], v: &[F], n: usize) {
    for i in 0..n {
        if x[i] < 0.0 && y[i] > x[i] {
            z[i] += u[i] * v[i]
        }
    }
}

fn split_square(x: &mut [F], y: &mut [F], z: &mut [F], u: &[F], v: &[F], n: usize) {
    for i in 0..n {
        if x[i] > y[i] {
            x[i] += y[i] * u[i];
            if n > 10 {
                z[i] += u[i] * u[i]
            } else {
                z[i] = u[i] * v[i] + 1.0
            }
        } else {
            y[i] = x[i] + v[i] * v[i];
            z[i] = x[i] + u[i] * u[i]
        }
    }
}

fn nonzero_mix(x: &mut [F], y: &[F], z: &[F], n: usize) {
    for i in 0..n {
        if y[i] != 0.0 {
            x[i] += y[i] * z[i]
        }
    }
}

fn greater_mix(x: &mut [F], y: &[F], z: &[F], n: usize) {
    for i in 0..n {
        if x[i] > y[i] {
            x[i] += y[i] * z[i]
        }
    }
}

fn reflected_mix(x: &mut [F], y: &mut [F], z: &[F], n: usize) {
    for i in 0..n {
        let value = x[n - 1 - i] + y[i] * z[i];
        x[i] = value - 1.0;
        y[i] = value
    }
}

fn twin_mix(x: &mut [F], y: &mut [F], z: &[F], u: &[F], v: &[F], n: usize) {
    for i in 0..n {
        let value = y[i] * z[i] + x[i] * u[i] + v[i];
        x[i] = value - 1.0;
        y[i] = value
    }
}

fn indexed_pair(x: &mut [F], y: &[F], n: usize) {
    let mut prev = n - 1;
    for i in 0..n {
        x[i] = (y[i] + y[prev]) * 0.5;
        prev = i
    }
}

fn indexed_triple(x: &mut [F], y: &[F], n: usize) {
    let mut prev = n - 1;
    let mut older = n - 2;
    for i in 0..n {
        x[i] = (y[i] + y[prev] + y[older]) * 0.333;
        older = prev;
        prev = i
    }
}

fn broadcast_head(x: &mut [F], n: usize) {
    for i in 0..n {
        x[i] = x[0]
    }
}

fn diagonal_mix(x: &mut [F], y: &[F], z: &[F], m: usize) {
    for i in 0..m {
        let p = i * m + i;
        x[p] += y[p] * z[p]
    }
}

fn identity_columns(x: &mut [F], m: usize) {
    for i in 0..m {
        for j in 0..m {
            x[j * m + i] = 0.0
        }
        x[i * m + i] = 1.0
    }
}

fn north_west(x: &mut [F], m: usize) {
    for i in 1..m {
        for j in 1..m {
            let p = i * m + j;
            x[p] = x[p - 1] + x[p - m]
        }
    }
}

fn ordered_sum(x: &mut [F], y: &[F], n: usize) {
    let mut total: F = 0.0;
    for i in 0..n {
        total += y[i]
    }
    x[0] = total
}

fn eight_quads(x: &mut [F], y: &[F]) {
    let mut total: F = 0.0;
    for i in 0..8 {
        let mut local: F = 0.0;
        for j in 0..4 {
            local += y[4 * i + j]
        }
        total += local
    }
    x[0] = total
}

fn ordered_product(x: &mut [F], y: &[F], n: usize) {
    let mut value: F = 1.0;
    for i in 0..n {
        value *= y[i]
    }
    x[0] = value
}

fn inner_product(x: &mut [F], y: &[F], z: &[F], n: usize) {
    let mut total: F = 0.0;
    for i in 0..n {
        total += y[i] * z[i]
    }
    x[0] = total
}

fn maximum(x: &mut [F], y: &[F], n: usize) {
    let mut best = y[0];
    for i in 0..n {
        if y[i] > best {
            best = y[i]
        }
    }
    x[0] = best
}

fn argmax(x: &mut [F], y: &[F], n: usize) {
    let mut best = y[0];
    let mut pos: usize = 0;
    for i in 0..n {
        if y[i] > best {
            best = y[i];
            pos = i
        }
    }
    x[0] = best;
    x[1] = (pos) as F
}

fn minimum(x: &mut [F], y: &[F], n: usize) {
    let mut best = y[0];
    for i in 1..n {
        if y[i] < best {
            best = y[i]
        }
    }
    x[0] = best
}

fn decay(x: &mut [F], n: usize) {
    let mut value: F = 1.0;
    for _ in 0..n / 2 {
        value *= 0.99
    }
    x[0] = value
}

fn magnitude_argmax(x: &mut [F], y: &[F], n: usize, step: usize) {
    let mut best = (y[0]).abs();
    let mut pos: usize = 0;
    for i in 1..n {
        let value = (y[i * step]).abs();
        if value > best {
            best = value;
            pos = i
        }
    }
    x[0] = best;
    x[1] = (pos) as F
}

fn sum_of_pairs(x: &mut [F], y: &mut [F], z: &mut [F], u: &[F], v: &[F], w: &[F], n: usize) {
    let mut total: F = 0.0;
    for i in 0..n {
        x[i] = u[i] + v[i];
        total += x[i];
        y[i] = u[i] + w[i];
        total += y[i]
    }
    z[0] = total
}

fn matrix_argmax(x: &mut [F], y: &[F], m: usize) {
    let mut best = y[0];
    let mut row: usize = 0;
    let mut col: usize = 0;
    for i in 0..m {
        for j in 0..m {
            let value = y[i * m + j];
            if value > best {
                best = value;
                row = i;
                col = j
            }
        }
    }
    x[0] = best;
    x[1] = (row) as F;
    x[2] = (col) as F
}

fn matrix_max(x: &mut [F], y: &[F], m: usize) {
    let mut best = y[0];
    for i in 0..m {
        for j in 0..m {
            let value = y[i * m + j];
            if value > best {
                best = value
            }
        }
    }
    x[0] = best
}

fn positive_sum(x: &mut [F], y: &[F], n: usize) {
    let mut total: F = 0.0;
    for i in 0..n {
        if y[i] > 0.0 {
            total += y[i]
        }
    }
    x[0] = total
}

fn inclusive_sum(x: &mut [F], y: &[F], n: usize) {
    let mut total: F = 0.0;
    for i in 0..n {
        total += y[i];
        x[i] = total
    }
}

fn peak_magnitude(x: &mut [F], y: &[F], n: usize) {
    let mut peak = (y[0]).abs();
    for i in 0..n {
        let value = (y[i]).abs();
        if value > peak {
            peak = value
        }
    }
    x[0] = peak
}

fn recursive_filter(x: &mut [F], y: &[F], n: usize) {
    for i in 1..n {
        x[i] += x[i - 1] * y[i]
    }
}

fn second_order_filter(x: &mut [F], y: &[F], z: &[F], n: usize) {
    for i in 2..n {
        x[i] = x[i] + x[i - 1] * y[i] + x[i - 2] * z[i]
    }
}

fn coupled_filter(x: &mut [F], y: &mut [F], z: &[F], u: &[F], v: &[F], n: usize) {
    for i in 1..n {
        x[i] = y[i - 1] + z[i] * u[i];
        y[i] = x[i] + z[i] * v[i]
    }
}

fn last_negative(x: &mut [F], y: &[F], n: usize) {
    let mut found = n;
    for i in 0..n {
        if y[i] < 0.0 {
            found = i
        }
    }
    x[0] = if found == n { -1.0 } else { (found) as F }
}

fn first_above(x: &mut [F], y: &[F], n: usize) {
    let mut found = n;
    let mut value: F = -1.0;
    for i in 0..n {
        if y[i] > 1.0 {
            found = i;
            value = y[i];
            break;
        }
    }
    x[0] = if found == n { -2.0 } else { (found) as F };
    x[1] = value
}

fn pack_positive(x: &mut [F], y: &[F], n: usize) {
    let mut cursor = 0usize;
    for i in 0..n {
        if y[i] > 0.0 {
            x[cursor] = y[i];
            cursor += 1
        }
    }
}

fn unpack_positive(x: &mut [F], y: &[F], n: usize) {
    let mut cursor = 0usize;
    for i in 0..n {
        if x[i] > 0.0 {
            x[i] = y[cursor];
            cursor += 1
        }
    }
}

fn pack_columns(x: &mut [F], y: &[F], z: &[F], m: usize) {
    let mut cursor = 0usize;
    for i in 0..m {
        for j in 0..m {
            let k = j * m + i;
            if z[k] > 0.0 {
                x[cursor] = y[k];
                cursor += 1
            }
        }
    }
}

fn scaled_five(x: &mut [F], y: &[F], z: &[F], n: usize) {
    let scale = z[0];
    for i in 0..n / 5 {
        let k = i * 5;
        x[k] += scale * y[k];
        x[k + 1] += scale * y[k + 1];
        x[k + 2] += scale * y[k + 2];
        x[k + 3] += scale * y[k + 3];
        x[k + 4] += scale * y[k + 4]
    }
}

fn vector_sum(x: &mut [F], y: &[F], z: &[F], n: usize) {
    for i in 0..n {
        x[i] = y[i] + z[i]
    }
}

fn dot_five(x: &mut [F], y: &[F], z: &[F], n: usize) {
    let mut total: F = 0.0;
    for i in 0..n / 5 {
        let k = i * 5;
        total += y[k] * z[k];
        total += y[k + 1] * z[k + 1];
        total += y[k + 2] * z[k + 2];
        total += y[k + 3] * z[k + 3];
        total += y[k + 4] * z[k + 4]
    }
    x[0] = total
}

fn indexed_five(x: &mut [F], y: &[F], z: &[F], n: usize, idx: &[usize]) {
    let scale = z[0];
    for i in 0..n / 5 {
        let k = i * 5;
        x[k] += scale * y[idx[k]];
        x[k + 1] += scale * y[idx[k + 1]];
        x[k + 2] += scale * y[idx[k + 2]];
        x[k + 3] += scale * y[idx[k + 3]];
        x[k + 4] += scale * y[idx[k + 4]]
    }
}

fn upper_half_sum(x: &mut [F], y: &[F], n: usize) {
    for i in 0..n / 2 {
        x[i] = x[n / 2 + i] + y[i]
    }
}

fn overlap_four(x: &mut [F], y: &[F], n: usize) {
    for i in 0..n - 8 {
        x[i + 4] = x[i + 8] + y[i]
    }
}

fn overlap_ahead(x: &mut [F], y: &[F], n: usize) {
    for i in 0..n - 64 {
        x[i + 1] = x[i + 64] + y[i]
    }
}

fn overlap_lag(x: &mut [F], y: &[F], n: usize) {
    for i in 0..n - 64 {
        x[i + 64] = x[i] + y[i]
    }
}

fn add_assign(x: &mut [F], y: &[F], n: usize) {
    for i in 0..n {
        x[i] += y[i]
    }
}

fn sign_quadratic(x: &mut [F], y: &[F], z: &[F], u: &[F], n: usize) {
    for i in 0..n {
        if u[i] < 0.0 {
            x[i] += y[i] * z[i]
        } else if u[i] == 0.0 {
            x[i] += y[i] * y[i]
        } else {
            x[i] += z[i] * z[i]
        }
    }
}

fn selected_square(x: &mut [F], y: &[F], z: &[F], u: &[F], v: &[F], n: usize, idx: &[usize]) {
    for i in 0..n {
        let choice = idx[i] % 4;
        let a = if choice == 0 {
            y[i]
        } else if choice == 1 {
            z[i]
        } else if choice == 2 {
            u[i]
        } else {
            v[i]
        };
        x[i] += a * a
    }
}

fn sign_product(x: &mut [F], y: &[F], z: &[F], u: &[F], n: usize) {
    for i in 0..n {
        if u[i] <= 0.0 {
            x[i] += y[i] * z[i]
        } else {
            x[i] += y[i] * y[i]
        }
    }
}

fn circular_sum(x: &mut [F], y: &[F], z: &[F], n: usize) {
    for i in 0..n {
        x[i] = F::sin(y[i]) + F::cos(z[i])
    }
}

fn index_scale(x: &mut [F], y: &[F], z: &[F], n: usize) {
    for i in 0..n {
        let factor: F = (i + 1) as F;
        x[i] = y[i] + z[i] * factor
    }
}

fn even_scale(x: &mut [F], y: &[F], n: usize) {
    let mut factor: F = 0.0;
    for i in 0..n {
        factor += 2.0;
        x[i] = factor * y[i]
    }
}

fn square_and_mix(x: &mut [F], y: &mut [F], z: &[F], u: &[F], v: &[F], n: usize) {
    for i in 0..n {
        x[i] = y[i] + multiply(u[i], u[i]);
        y[i] = z[i] + u[i] * v[i]
    }
}

fn guarded_mix(x: &mut [F], y: &[F], z: &[F], u: &[F], n: usize) {
    for i in 0..n {
        if u[i] < 0.0 {
            break;
        };
        x[i] += y[i] * z[i]
    }
}

fn stop_after_mix(x: &mut [F], y: &[F], z: &[F], n: usize) {
    for i in 0..n {
        x[i] += y[i] * z[i];
        if z[i] > y[i] {
            break;
        }
    }
}

fn scatter_mix(x: &mut [F], y: &[F], z: &[F], u: &[F], n: usize, idx: &[usize]) {
    for i in 0..n {
        x[idx[i]] = y[i] + z[i] * u[i]
    }
}

fn gather_scaled(x: &mut [F], y: &[F], n: usize, idx: &[usize]) {
    for i in 0..n {
        x[i] += y[idx[i]] * 0.75
    }
}

fn indexed_update(x: &mut [F], y: &[F], z: &[F], n: usize, idx: &[usize]) {
    for i in 0..n {
        let p = idx[i];
        x[p] = y[p] + z[i]
    }
}

fn reflected_gather(x: &mut [F], y: &[F], z: &[F], u: &[F], n: usize, idx: &[usize]) {
    for i in 0..n {
        let p = n - 1 - idx[i];
        x[i] = y[i] + z[p] * u[i]
    }
}

fn gather_dot(x: &mut [F], y: &[F], z: &[F], n: usize, idx: &[usize]) {
    let mut total: F = 0.0;
    for i in 0..n {
        total += y[i] * z[idx[i]]
    }
    x[0] = total
}

fn row_gather_dot(x: &mut [F], y: &[F], z: &[F], m: usize, idx: &[usize]) {
    let mut total: F = 0.0;
    let offset = (m / 2 - 1) * m;
    for i in 0..m - 1 {
        total += y[i + 1] * z[offset + idx[i]]
    }
    x[0] = total
}

fn repeated_coefficient(x: &mut [F], y: &[F], z: &[F], u: &[F], n: usize) {
    for i in 0..n {
        x[i] = y[i] + z[i / 2] * u[i]
    }
}

fn multiply_call(x: &mut [F], y: &[F], z: &[F], n: usize) {
    for i in 0..n {
        x[i] += multiply(y[i], z[i])
    }
}

fn vector_copy(x: &mut [F], y: &[F], n: usize) {
    for i in 0..n {
        x[i] = y[i]
    }
}

fn gather_copy(x: &mut [F], y: &[F], n: usize, idx: &[usize]) {
    for i in 0..n {
        x[i] = y[idx[i]]
    }
}

fn scatter_copy(x: &mut [F], y: &[F], n: usize, idx: &[usize]) {
    for i in 0..n {
        x[idx[i]] = y[i]
    }
}

fn positive_copy(x: &mut [F], y: &[F], n: usize) {
    for i in 0..n {
        if y[i] > 0.0 {
            x[i] = y[i]
        }
    }
}

fn multiply_assign(x: &mut [F], y: &[F], n: usize) {
    for i in 0..n {
        x[i] *= y[i]
    }
}

fn add_product(x: &mut [F], y: &[F], z: &[F], n: usize) {
    for i in 0..n {
        x[i] += y[i] * z[i]
    }
}

fn add_scaled(x: &mut [F], y: &[F], n: usize) {
    for i in 0..n {
        x[i] += y[i] * 0.75
    }
}

fn add_pair(x: &mut [F], y: &[F], z: &[F], n: usize) {
    for i in 0..n {
        x[i] += y[i] + z[i]
    }
}

fn multiply_pair(x: &mut [F], y: &[F], z: &[F], n: usize) {
    for i in 0..n {
        x[i] = x[i] * y[i] * z[i]
    }
}

fn triple_symmetric(x: &mut [F], y: &[F], z: &[F], u: &[F], v: &[F], w: &[F], q: &[F], n: usize) {
    for i in 0..n {
        let a = y[i];
        let b = z[i];
        let c = u[i];
        let d = v[i];
        let e = w[i];
        let f = q[i];
        let group0 = a * b * c
            + a * b * d
            + a * b * e
            + a * b * f
            + a * c * d
            + a * c * e
            + a * c * f
            + a * d * e
            + a * d * f
            + a * e * f;
        let group1 = b * c * d + b * c * e + b * c * f + b * d * e + b * d * f + b * e * f;
        let group2 = c * d * e + c * d * f + c * e * f;
        let group3 = d * e * f;
        x[i] = group0 * group1 * group2 * group3
    }
}

include!("matrices.rs");

#[derive(Clone)]
struct Data {
    x: Vec<F>,
    y: Vec<F>,
    z: Vec<F>,
    u: Vec<F>,
    v: Vec<F>,
    w: Vec<F>,
    q: Vec<F>,
    g: Vec<F>,
    h: Vec<F>,
}
fn generate(len: usize, mut state: u64) -> Vec<F> {
    (0..len)
        .map(|_| {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            ((state >> 48) as F - 32768.0) / 131072.0
        })
        .collect()
}
fn hash(values: &[F], start: u64) -> u64 {
    values.iter().fold(start, |h, x| {
        (h ^ u64::from(x.to_bits())).wrapping_mul(1099511628211)
    })
}
#[inline(never)]
fn apply(id: usize, buf: &mut Data, n: usize, m: usize, step: usize, idx: &[usize]) {
    match id {
        0 => increment(&mut buf.x, &buf.y, n),
        1 => odd_neighbor(&mut buf.x, &buf.y, n),
        2 => even_polynomial(&mut buf.x, &buf.y, &buf.z, &buf.u, n),
        3 => shift_backward(&mut buf.x, &buf.y, n),
        4 => reverse_increment(&mut buf.x, &buf.y, n),
        5 => head_bias(&mut buf.x, &buf.y, n),
        6 => middle_bias(&mut buf.x, &buf.y, n),
        7 => mirror_lower(&mut buf.x, &buf.y, m),
        8 => triangular_update(&mut buf.x, &buf.y, m),
        9 => transpose_scale(&mut buf.x, &buf.y, &buf.z, m),
        10 => adjacent_five(&mut buf.x, n),
        11 => triangular_convolution(&mut buf.x, &buf.y, m),
        12 => diagonal_prefix(&mut buf.x, &buf.y, m),
        13 => row_prefix(&mut buf.x, &buf.y, m),
        14 => lookahead_add(&mut buf.x, &buf.y, n),
        15 => reverse_accumulate(&mut buf.x, &buf.y, n),
        16 => expand_positive(&mut buf.x, &buf.y, &buf.z, &buf.u, &buf.v, n),
        17 => choose_addend(&mut buf.x, &buf.y, &buf.z, &buf.u, &buf.v, n),
        18 => flatten_mix(&mut buf.x, &buf.y, &buf.z, &buf.u, m),
        19 => column_weighted_scan(&mut buf.x, &buf.y, &buf.z, m),
        20 => paired_mix(&mut buf.x, &buf.y, &buf.z, &buf.u, &buf.v, n),
        21 => decimate_update(&mut buf.x, &mut buf.y, &buf.z, &buf.u, n),
        22 => shifted_row(&mut buf.x, &buf.y, &buf.z, m),
        23 => packed_triangle(&mut buf.x, &buf.y, m),
        24 => product_accumulate(&mut buf.x, &mut buf.y, &buf.z, &buf.u, &buf.v, n),
        25 => branch_carry(&mut buf.x, &buf.y, &mut buf.z, &buf.u, &buf.v, n),
        26 => split_store(&mut buf.x, &mut buf.y, &buf.z, &buf.u, &buf.v, n),
        27 => lookahead_mix(&mut buf.x, &buf.y, &buf.z, n),
        28 => strided_add(&mut buf.x, &buf.y, n, step),
        29 => stepped_add(&mut buf.x, &buf.y, n, step),
        30 => half_shift(&mut buf.x, &buf.y, n),
        31 => stepped_lookahead(&mut buf.x, &buf.y, n, step),
        32 => sliding_convolution(&mut buf.x, &buf.y, &buf.z, n),
        33 => opposite_neighbors(&mut buf.x, &mut buf.y, &buf.z, &buf.u, &buf.v, n),
        34 => scale_lookahead(&mut buf.x, &mut buf.y, &buf.z, &buf.u, n),
        35 => crossing_neighbors(&mut buf.x, &mut buf.y, &buf.z, &buf.u, n),
        36 => update_scan(&mut buf.x, &mut buf.y, &buf.z, &buf.u, n),
        37 => lag_four(&mut buf.x, &buf.y, n),
        38 => square_carry(&mut buf.x, &buf.y, &buf.z, &mut buf.u, n),
        39 => column_prefix(&mut buf.x, &buf.y, m),
        40 => triangular_square(&mut buf.x, &buf.y, m),
        41 => lower_sum(&mut buf.x, &buf.y, &buf.z, m),
        42 => orthogonal_scans(&mut buf.x, &mut buf.y, &buf.z, m),
        43 => transposed_scans(&mut buf.x, &mut buf.y, &buf.z, m),
        44 => weighted_columns(&mut buf.x, &mut buf.y, &buf.z, &buf.u, &buf.v, m),
        45 => product_neighbors(&mut buf.x, &mut buf.y, &buf.z, &buf.u, n),
        46 => biased_prefix(&mut buf.x, &buf.y, &buf.z, &buf.u, n),
        47 => twice_updated(&mut buf.x, &mut buf.y, &buf.z, &buf.u, &buf.v, n),
        48 => overwrite_next(&mut buf.x, &mut buf.y, &buf.z, &buf.u, n),
        49 => quadratic_neighbors(&mut buf.x, &buf.y, &buf.z, &mut buf.u, n),
        50 => overlapping_pair(&mut buf.x, &buf.y, &buf.z, &buf.v, n),
        51 => squared_mix(&mut buf.x, &buf.y, &buf.z, &buf.u, n),
        52 => replace_scale(&mut buf.x, &mut buf.y, &buf.z, &buf.u, &buf.v, n),
        53 => delayed_scale(&mut buf.x, &mut buf.y, &buf.z, &buf.u, &buf.v, n),
        54 => delayed_product(&mut buf.x, &mut buf.y, &buf.z, &mut buf.u, &buf.v, n),
        55 => adjacent_products(&mut buf.x, &buf.y, &buf.z, n),
        56 => masked_difference(&mut buf.x, &buf.y, &mut buf.z, &buf.u, n),
        57 => rolling_pair(&mut buf.x, &buf.y, n),
        58 => rolling_triple(&mut buf.x, &buf.y, n),
        59 => alternating_column(&mut buf.x, &buf.y, &mut buf.z, &buf.u, m),
        60 => last_row_carry(&mut buf.x, &mut buf.y, &buf.z, m),
        61 => held_square(&buf.x, &mut buf.y, &buf.z, &buf.u, &mut buf.v, &buf.w, n),
        62 => shifted_product(&mut buf.x, &buf.y, &mut buf.z, &buf.u, n),
        63 => positive_mix(&mut buf.x, &buf.y, &buf.z, n),
        64 => masked_pair(&mut buf.x, &mut buf.y, &buf.z, &buf.u, &buf.v, n),
        65 => conditional_product(&mut buf.x, &mut buf.y, &mut buf.z, &buf.u, &buf.v, n),
        66 => conditional_replace(&mut buf.x, &mut buf.y, &buf.z, &buf.u, &buf.v, n),
        67 => guarded_column(&mut buf.x, &buf.y, &buf.z, m),
        68 => column_and_tail(
            &mut buf.x, &buf.y, &buf.z, &mut buf.u, &buf.v, &buf.w, &buf.q, m,
        ),
        69 => half_coefficient(&mut buf.x, &buf.y, &buf.z, &buf.u, n),
        70 => conditional_carry(&mut buf.x, &mut buf.y, &buf.z, &buf.u, &buf.v, n),
        71 => alternate_negate(&mut buf.x, &mut buf.y, &mut buf.z, &buf.u, &buf.v, n),
        72 => nested_negate(&mut buf.x, &mut buf.y, &mut buf.z, &buf.u, &buf.v, n),
        73 => negative_mix(&buf.x, &buf.y, &mut buf.z, &buf.u, &buf.v, n),
        74 => split_square(&mut buf.x, &mut buf.y, &mut buf.z, &buf.u, &buf.v, n),
        75 => nonzero_mix(&mut buf.x, &buf.y, &buf.z, n),
        76 => greater_mix(&mut buf.x, &buf.y, &buf.z, n),
        77 => reflected_mix(&mut buf.x, &mut buf.y, &buf.z, n),
        78 => twin_mix(&mut buf.x, &mut buf.y, &buf.z, &buf.u, &buf.v, n),
        79 => indexed_pair(&mut buf.x, &buf.y, n),
        80 => indexed_triple(&mut buf.x, &buf.y, n),
        81 => broadcast_head(&mut buf.x, n),
        82 => diagonal_mix(&mut buf.x, &buf.y, &buf.z, m),
        83 => identity_columns(&mut buf.x, m),
        84 => north_west(&mut buf.x, m),
        85 => ordered_sum(&mut buf.x, &buf.y, n),
        86 => eight_quads(&mut buf.x, &buf.y),
        87 => ordered_product(&mut buf.x, &buf.y, n),
        88 => inner_product(&mut buf.x, &buf.y, &buf.z, n),
        89 => maximum(&mut buf.x, &buf.y, n),
        90 => argmax(&mut buf.x, &buf.y, n),
        91 => minimum(&mut buf.x, &buf.y, n),
        92 => decay(&mut buf.x, n),
        93 => magnitude_argmax(&mut buf.x, &buf.y, n, step),
        94 => sum_of_pairs(
            &mut buf.x, &mut buf.y, &mut buf.z, &buf.u, &buf.v, &buf.w, n,
        ),
        95 => matrix_argmax(&mut buf.x, &buf.y, m),
        96 => matrix_max(&mut buf.x, &buf.y, m),
        97 => positive_sum(&mut buf.x, &buf.y, n),
        98 => inclusive_sum(&mut buf.x, &buf.y, n),
        99 => peak_magnitude(&mut buf.x, &buf.y, n),
        100 => recursive_filter(&mut buf.x, &buf.y, n),
        101 => second_order_filter(&mut buf.x, &buf.y, &buf.z, n),
        102 => coupled_filter(&mut buf.x, &mut buf.y, &buf.z, &buf.u, &buf.v, n),
        103 => last_negative(&mut buf.x, &buf.y, n),
        104 => first_above(&mut buf.x, &buf.y, n),
        105 => pack_positive(&mut buf.x, &buf.y, n),
        106 => unpack_positive(&mut buf.x, &buf.y, n),
        107 => pack_columns(&mut buf.x, &buf.y, &buf.z, m),
        108 => scaled_five(&mut buf.x, &buf.y, &buf.z, n),
        109 => vector_sum(&mut buf.x, &buf.y, &buf.z, n),
        110 => dot_five(&mut buf.x, &buf.y, &buf.z, n),
        111 => indexed_five(&mut buf.x, &buf.y, &buf.z, n, idx),
        112 => upper_half_sum(&mut buf.x, &buf.y, n),
        113 => overlap_four(&mut buf.x, &buf.y, n),
        114 => overlap_ahead(&mut buf.x, &buf.y, n),
        115 => overlap_lag(&mut buf.x, &buf.y, n),
        116 => add_assign(&mut buf.x, &buf.y, n),
        117 => sign_quadratic(&mut buf.x, &buf.y, &buf.z, &buf.u, n),
        118 => selected_square(&mut buf.x, &buf.y, &buf.z, &buf.u, &buf.v, n, idx),
        119 => sign_product(&mut buf.x, &buf.y, &buf.z, &buf.u, n),
        120 => circular_sum(&mut buf.x, &buf.y, &buf.z, n),
        121 => index_scale(&mut buf.x, &buf.y, &buf.z, n),
        122 => even_scale(&mut buf.x, &buf.y, n),
        123 => square_and_mix(&mut buf.x, &mut buf.y, &buf.z, &buf.u, &buf.v, n),
        124 => guarded_mix(&mut buf.x, &buf.y, &buf.z, &buf.u, n),
        125 => stop_after_mix(&mut buf.x, &buf.y, &buf.z, n),
        126 => scatter_mix(&mut buf.x, &buf.y, &buf.z, &buf.u, n, idx),
        127 => gather_scaled(&mut buf.x, &buf.y, n, idx),
        128 => indexed_update(&mut buf.x, &buf.y, &buf.z, n, idx),
        129 => reflected_gather(&mut buf.x, &buf.y, &buf.z, &buf.u, n, idx),
        130 => gather_dot(&mut buf.x, &buf.y, &buf.z, n, idx),
        131 => row_gather_dot(&mut buf.x, &buf.y, &buf.z, m, idx),
        132 => repeated_coefficient(&mut buf.x, &buf.y, &buf.z, &buf.u, n),
        133 => multiply_call(&mut buf.x, &buf.y, &buf.z, n),
        134 => vector_copy(&mut buf.x, &buf.y, n),
        135 => gather_copy(&mut buf.x, &buf.y, n, idx),
        136 => scatter_copy(&mut buf.x, &buf.y, n, idx),
        137 => positive_copy(&mut buf.x, &buf.y, n),
        138 => multiply_assign(&mut buf.x, &buf.y, n),
        139 => add_product(&mut buf.x, &buf.y, &buf.z, n),
        140 => add_scaled(&mut buf.x, &buf.y, n),
        141 => add_pair(&mut buf.x, &buf.y, &buf.z, n),
        142 => multiply_pair(&mut buf.x, &buf.y, &buf.z, n),
        143 => triple_symmetric(
            &mut buf.x, &buf.y, &buf.z, &buf.u, &buf.v, &buf.w, &buf.q, n,
        ),
        144 => chained_product(&mut buf.x, &mut buf.y, &buf.z, &buf.u, &buf.v, m),
        145 => balanced_product(
            &mut buf.x, &mut buf.y, &mut buf.z, &buf.u, &buf.v, &buf.w, &buf.q, m,
        ),
        146 => scaled_matrix_product(&mut buf.x, &buf.y, &buf.z, m),
        147 => rank_updates_and_products(
            &mut buf.x, &mut buf.y, &mut buf.z, &buf.u, &buf.v, &buf.w, &buf.q, &buf.g, &buf.h, m,
        ),
        148 => weighted_matrix_vectors(&mut buf.x, &mut buf.y, &buf.z, &buf.u, &buf.v, m),
        149 => symmetric_product(&mut buf.x, &buf.y, &buf.z, m),
        150 => symmetric_rank(&mut buf.x, &buf.y, m),
        151 => symmetric_rank_pair(&mut buf.x, &buf.y, &buf.z, m),
        152 => triangular_product(&mut buf.x, &buf.y, m),
        153 => normal_product(&mut buf.x, &mut buf.y, &buf.z, &buf.u, m),
        154 => dual_projection(&mut buf.x, &mut buf.y, &buf.z, &buf.u, &buf.v, m),
        155 => transpose_projection(&mut buf.x, &mut buf.y, &buf.z, &buf.u, &buf.v, m),
        156 => tensor_contraction(&mut buf.x, &mut buf.y, &buf.z, m),
        157 => square_root_factor(&mut buf.x, m),
        158 => toeplitz_recursion(&mut buf.x, &mut buf.y, &buf.z, m),
        159 => orthogonalize_columns(&mut buf.x, &mut buf.y, &mut buf.z, m),
        160 => triangular_factor(&mut buf.x, m),
        161 => factor_and_solve(&mut buf.x, &mut buf.y, &mut buf.z, &buf.u, m),
        162 => lower_solve(&mut buf.x, &buf.y, &buf.z, m),
        163 => sample_covariance(&mut buf.x, &mut buf.y, &mut buf.z, m),
        164 => column_correlation(&mut buf.x, &mut buf.y, &mut buf.z, &mut buf.u, m),
        165 => three_point(&mut buf.x, &mut buf.y, n),
        166 => five_point(&mut buf.x, &mut buf.y, m),
        167 => heat_diffusion(&mut buf.x, &mut buf.y, m),
        168 => in_place_average(&mut buf.x, m),
        169 => field_evolution(&mut buf.x, &mut buf.y, &mut buf.z, &buf.u, m),
        170 => implicit_sweeps(&mut buf.x, &mut buf.y, &mut buf.z, &mut buf.u, m),
        171 => recursive_blur(&mut buf.x, &buf.y, &mut buf.z, &mut buf.u, m),
        _ => unreachable!(),
    }
}
pub fn bench(name: &str, id: usize, dim: usize, rounds: usize, mask: usize) -> (u64, u64) {
    let n = if dim == 16 {
        dim * dim * dim
    } else if dim == 64 {
        dim * dim
    } else {
        dim
    };
    let mut idx: Vec<_> = (0..n).map(|i| (i * 37 + 13) % n).collect();
    let mut base = Data {
        x: generate(n, 1234567),
        y: generate(n, 1235484),
        z: generate(n, 1236401),
        u: generate(n, 1237318),
        v: generate(n, 1238235),
        w: generate(n, 1239152),
        q: generate(n, 1240069),
        g: generate(n, 1240986),
        h: generate(n, 1241903),
    };
    if name.starts_with("ordered_product_") {
        for y in &mut base.y {
            *y = 1.0 + *y * 0.01;
        }
    }
    if name.starts_with("row_gather_dot_") {
        for slot in &mut idx[..dim] {
            *slot %= dim;
        }
    }
    if name.starts_with("guarded_mix_") {
        for u in &mut base.u {
            *u = u.abs();
        }
    }
    if name.starts_with("stop_after_mix_") {
        for z in &mut base.z[..n - 1] {
            *z -= 0.5;
        }
    }
    let factor = name.starts_with("square_root_factor_")
        || name.starts_with("triangular_factor_")
        || name.starts_with("factor_and_solve_");
    if factor || name.starts_with("lower_solve_") {
        for i in 0..dim {
            base.x[i * dim + i] += 32.0;
            base.y[i * dim + i] += 32.0;
            for j in 0..i {
                base.x[i * dim + j] = base.x[j * dim + i];
            }
        }
    }
    if name.starts_with("toeplitz_recursion_") {
        for a in &mut base.z[..dim] {
            *a *= 0.01;
        }
    }
    let mut buf = base.clone();
    let mut ns = 0;
    let mut digest = 14695981039346656037u64;
    for round in 0..rounds {
        let k = round % n;
        if !factor {
            base.x.swap(k, (k + 1) % n);
        }
        if !name.starts_with("lower_solve_") {
            base.y.swap(k, (k + 1) % n);
        }
        if mask & 1 == 0 {
            buf.x.swap(k, (k + 1) % n);
        }
        if mask & 2 == 0 && !name.starts_with("lower_solve_") {
            buf.y.swap(k, (k + 1) % n);
        }
        if mask & 1 != 0 {
            buf.x.copy_from_slice(&base.x);
        }
        if mask & 2 != 0 {
            buf.y.copy_from_slice(&base.y);
        }
        if mask & 4 != 0 {
            buf.z.copy_from_slice(&base.z);
        }
        if mask & 8 != 0 {
            buf.u.copy_from_slice(&base.u);
        }
        if mask & 16 != 0 {
            buf.v.copy_from_slice(&base.v);
        }
        if mask & 32 != 0 {
            buf.w.copy_from_slice(&base.w);
        }
        if mask & 64 != 0 {
            buf.q.copy_from_slice(&base.q);
        }
        if mask & 128 != 0 {
            buf.g.copy_from_slice(&base.g);
        }
        if mask & 256 != 0 {
            buf.h.copy_from_slice(&base.h);
        }
        let start = std::time::Instant::now();
        apply(id, &mut buf, n, dim, 1, &idx);
        ns += start.elapsed().as_nanos() as u64;
        if mask & 1 != 0 {
            digest = hash(&buf.x, digest);
        }
        if mask & 2 != 0 {
            digest = hash(&buf.y, digest);
        }
        if mask & 4 != 0 {
            digest = hash(&buf.z, digest);
        }
        if mask & 8 != 0 {
            digest = hash(&buf.u, digest);
        }
        if mask & 16 != 0 {
            digest = hash(&buf.v, digest);
        }
        if mask & 32 != 0 {
            digest = hash(&buf.w, digest);
        }
        if mask & 64 != 0 {
            digest = hash(&buf.q, digest);
        }
        if mask & 128 != 0 {
            digest = hash(&buf.g, digest);
        }
        if mask & 256 != 0 {
            digest = hash(&buf.h, digest);
        }
    }
    (ns, digest)
}
