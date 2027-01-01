fn chained_product(x: &mut [F], y: &mut [F], z: &[F], u: &[F], v: &[F], m: usize) {
    for i in 0..m {
        for j in 0..m {
            let p = i * m + j;
            let mut total: F = 0.0;
            for k in 0..m {
                total += 1.5 * z[i * m + k] * u[k * m + j]
            }
            x[p] = total
        }
    }
    for i in 0..m {
        for j in 0..m {
            let p = i * m + j;
            let mut total: F = 1.2 * y[p];
            for k in 0..m {
                total += x[i * m + k] * v[k * m + j]
            }
            y[p] = total
        }
    }
}

fn balanced_product(
    x: &mut [F],
    y: &mut [F],
    z: &mut [F],
    u: &[F],
    v: &[F],
    w: &[F],
    q: &[F],
    m: usize,
) {
    for i in 0..m {
        for j in 0..m {
            let p = i * m + j;
            let mut total: F = 0.0;
            for k in 0..m {
                total += u[i * m + k] * v[k * m + j]
            }
            x[p] = total
        }
    }
    for i in 0..m {
        for j in 0..m {
            let p = i * m + j;
            let mut total: F = 0.0;
            for k in 0..m {
                total += w[i * m + k] * q[k * m + j]
            }
            y[p] = total
        }
    }
    for i in 0..m {
        for j in 0..m {
            let p = i * m + j;
            let mut total: F = 0.0;
            for k in 0..m {
                total += x[i * m + k] * y[k * m + j]
            }
            z[p] = total
        }
    }
}

fn scaled_matrix_product(x: &mut [F], y: &[F], z: &[F], m: usize) {
    for i in 0..m {
        for j in 0..m {
            x[i * m + j] *= 1.2
        }
        for k in 0..m {
            for j in 0..m {
                x[i * m + j] += 1.5 * y[i * m + k] * z[k * m + j]
            }
        }
    }
}

fn rank_updates_and_products(
    x: &mut [F],
    y: &mut [F],
    z: &mut [F],
    u: &[F],
    v: &[F],
    w: &[F],
    q: &[F],
    g: &[F],
    h: &[F],
    m: usize,
) {
    for i in 0..m {
        for j in 0..m {
            let p = i * m + j;
            x[p] = x[p] + u[i] * v[j] + w[i] * q[j]
        }
    }
    for i in 0..m {
        for j in 0..m {
            y[i] += 1.2 * x[j * m + i] * g[j]
        }
    }
    for i in 0..m {
        y[i] += h[i]
    }
    for i in 0..m {
        for j in 0..m {
            z[i] += 1.5 * x[i * m + j] * y[j]
        }
    }
}

fn weighted_matrix_vectors(x: &mut [F], y: &mut [F], z: &[F], u: &[F], v: &[F], m: usize) {
    for i in 0..m {
        let mut a: F = 0.0;
        let mut b: F = 0.0;
        for j in 0..m {
            a = z[i * m + j] * v[j] + a;
            b = u[i * m + j] * v[j] + b
        }
        x[i] = a;
        y[i] = 1.5 * a + 1.2 * b
    }
}

fn symmetric_product(x: &mut [F], y: &[F], z: &[F], m: usize) {
    for i in 0..m {
        for j in 0..m {
            let p = i * m + j;
            let mut dot: F = 0.0;
            for k in 0..i {
                x[k * m + j] += 1.5 * y[p] * z[i * m + k];
                dot += y[k * m + j] * z[i * m + k]
            }
            x[p] = 1.2 * x[p] + 1.5 * y[p] * z[i * m + i] + 1.5 * dot
        }
    }
}

fn symmetric_rank(x: &mut [F], y: &[F], m: usize) {
    for i in 0..m {
        for j in 0..i + 1 {
            x[i * m + j] *= 1.2
        }
        for k in 0..m {
            for j in 0..i + 1 {
                x[i * m + j] += 1.5 * y[i * m + k] * y[j * m + k]
            }
        }
    }
}

fn symmetric_rank_pair(x: &mut [F], y: &[F], z: &[F], m: usize) {
    for i in 0..m {
        for j in 0..i + 1 {
            x[i * m + j] *= 1.2
        }
        for k in 0..m {
            for j in 0..i + 1 {
                x[i * m + j] +=
                    y[j * m + k] * 1.5 * z[i * m + k] + z[j * m + k] * 1.5 * y[i * m + k]
            }
        }
    }
}

fn triangular_product(x: &mut [F], y: &[F], m: usize) {
    for i in 0..m {
        for j in 0..m {
            let p = i * m + j;
            for k in i + 1..m {
                x[p] += y[k * m + i] * x[k * m + j]
            }
            x[p] *= 1.5
        }
    }
}

fn normal_product(x: &mut [F], y: &mut [F], z: &[F], u: &[F], m: usize) {
    for i in 0..m {
        x[i] = 0.0
    }
    for i in 0..m {
        let mut dot: F = 0.0;
        for j in 0..m {
            dot += z[i * m + j] * u[j]
        }
        y[i] = dot;
        for j in 0..m {
            x[j] += z[i * m + j] * dot
        }
    }
}

fn dual_projection(x: &mut [F], y: &mut [F], z: &[F], u: &[F], v: &[F], m: usize) {
    for i in 0..m {
        x[i] = 0.0
    }
    for i in 0..m {
        y[i] = 0.0;
        for j in 0..m {
            let a = z[i * m + j];
            x[j] += u[i] * a;
            y[i] += a * v[j]
        }
    }
}

fn transpose_projection(x: &mut [F], y: &mut [F], z: &[F], u: &[F], v: &[F], m: usize) {
    for i in 0..m {
        for j in 0..m {
            x[i] += z[i * m + j] * u[j]
        }
    }
    for i in 0..m {
        for j in 0..m {
            y[i] += z[j * m + i] * v[j]
        }
    }
}

fn tensor_contraction(x: &mut [F], y: &mut [F], z: &[F], m: usize) {
    for i in 0..m {
        for j in 0..m {
            let start = (i * m + j) * m;
            for col in 0..m {
                let mut acc: F = 0.0;
                for k in 0..m {
                    acc += x[start + k] * z[k * m + col]
                }
                y[col] = acc
            }
            for col in 0..m {
                x[start + col] = y[col]
            }
        }
    }
}

fn square_root_factor(x: &mut [F], m: usize) {
    for i in 0..m {
        for j in 0..i {
            let p = i * m + j;
            for k in 0..j {
                x[p] -= x[i * m + k] * x[j * m + k]
            }
            x[p] /= x[j * m + j]
        }
        let d = i * m + i;
        for k in 0..i {
            let a = x[i * m + k];
            x[d] -= a * a
        }
        x[d] = (x[d]).sqrt()
    }
}

fn toeplitz_recursion(x: &mut [F], y: &mut [F], z: &[F], m: usize) {
    let mut gain = -z[0];
    x[0] = gain;
    let mut scale: F = 1.0;
    for i in 1..m {
        scale = (1.0 - gain * gain) * scale;
        let mut total: F = 0.0;
        for j in 0..i {
            total += z[i - 1 - j] * x[j]
        }
        gain = -(z[i] + total) / scale;
        for j in 0..i {
            y[j] = x[j] + gain * x[i - 1 - j]
        }
        for j in 0..i {
            x[j] = y[j]
        }
        x[i] = gain
    }
}

fn orthogonalize_columns(x: &mut [F], y: &mut [F], z: &mut [F], m: usize) {
    for i in 0..m {
        let mut norm: F = 0.0;
        for j in 0..m {
            let a = x[j * m + i];
            norm += a * a
        }
        y[i * m + i] = (norm).sqrt();
        for j in 0..m {
            let p = j * m + i;
            z[p] = x[p] / y[i * m + i]
        }
        for j in i + 1..m {
            let mut dot: F = 0.0;
            for k in 0..m {
                dot += z[k * m + i] * x[k * m + j]
            }
            y[i * m + j] = dot;
            for k in 0..m {
                x[k * m + j] -= z[k * m + i] * dot
            }
        }
    }
}

fn triangular_factor(x: &mut [F], m: usize) {
    for i in 0..m {
        for j in 0..i {
            let p = i * m + j;
            for k in 0..j {
                x[p] -= x[i * m + k] * x[k * m + j]
            }
            x[p] /= x[j * m + j]
        }
        for j in i..m {
            for k in 0..i {
                x[i * m + j] -= x[i * m + k] * x[k * m + j]
            }
        }
    }
}

fn factor_and_solve(x: &mut [F], y: &mut [F], z: &mut [F], u: &[F], m: usize) {
    for i in 0..m {
        for j in 0..i {
            let mut value = x[i * m + j];
            for k in 0..j {
                value -= x[i * m + k] * x[k * m + j]
            }
            x[i * m + j] = value / x[j * m + j]
        }
        for j in i..m {
            let mut value = x[i * m + j];
            for k in 0..i {
                value -= x[i * m + k] * x[k * m + j]
            }
            x[i * m + j] = value
        }
    }
    for i in 0..m {
        let mut value = u[i];
        for j in 0..i {
            value -= x[i * m + j] * y[j]
        }
        y[i] = value
    }
    for back in 0..m {
        let row = m - 1 - back;
        let mut value = y[row];
        for j in row + 1..m {
            value -= x[row * m + j] * z[j]
        }
        z[row] = value / x[row * m + row]
    }
}

fn lower_solve(x: &mut [F], y: &[F], z: &[F], m: usize) {
    for i in 0..m {
        x[i] = z[i];
        for j in 0..i {
            x[i] -= y[i * m + j] * x[j]
        }
        x[i] /= y[i * m + i]
    }
}

fn sample_covariance(x: &mut [F], y: &mut [F], z: &mut [F], m: usize) {
    let size: F = (m) as F;
    for i in 0..m {
        let mut sum: F = 0.0;
        for j in 0..m {
            sum += x[j * m + i]
        }
        y[i] = sum / size
    }
    for i in 0..m {
        for j in 0..m {
            let p = i * m + j;
            x[p] -= y[j]
        }
    }
    for i in 0..m {
        for j in i..m {
            let mut cross: F = 0.0;
            for k in 0..m {
                cross += x[k * m + i] * x[k * m + j]
            }
            let value = cross / (size - 1.0);
            z[i * m + j] = value;
            z[j * m + i] = value
        }
    }
}

fn column_correlation(x: &mut [F], y: &mut [F], z: &mut [F], u: &mut [F], m: usize) {
    let size: F = (m) as F;
    for i in 0..m {
        let mut sum: F = 0.0;
        for j in 0..m {
            sum += x[j * m + i]
        }
        y[i] = sum / size
    }
    for i in 0..m {
        let mut variance: F = 0.0;
        for j in 0..m {
            let delta = x[j * m + i] - y[i];
            variance += delta * delta
        }
        let sigma = (variance / size).sqrt();
        u[i] = if sigma <= 0.1 { 1.0 } else { sigma }
    }
    for i in 0..m {
        for j in 0..m {
            let p = i * m + j;
            x[p] -= y[j];
            x[p] /= (size).sqrt() * u[j]
        }
    }
    for i in 0..m {
        z[i * m + i] = 1.0;
        for j in i + 1..m {
            let mut cross: F = 0.0;
            for k in 0..m {
                cross += x[k * m + i] * x[k * m + j]
            }
            z[i * m + j] = cross;
            z[j * m + i] = cross
        }
    }
}

fn three_point(x: &mut [F], y: &mut [F], n: usize) {
    for _ in 0..4 {
        for i in 1..n - 1 {
            y[i] = 0.33333 * (x[i - 1] + x[i] + x[i + 1])
        }
        for i in 1..n - 1 {
            x[i] = 0.33333 * (y[i - 1] + y[i] + y[i + 1])
        }
    }
}

fn five_point(x: &mut [F], y: &mut [F], m: usize) {
    for _ in 0..4 {
        for i in 1..m - 1 {
            for j in 1..m - 1 {
                let p = i * m + j;
                y[p] = 0.2 * (x[p] + x[p - 1] + x[p + 1] + x[p + m] + x[p - m])
            }
        }
        for i in 1..m - 1 {
            for j in 1..m - 1 {
                let p = i * m + j;
                x[p] = 0.2 * (y[p] + y[p - 1] + y[p + 1] + y[p + m] + y[p - m])
            }
        }
    }
}

fn heat_diffusion(x: &mut [F], y: &mut [F], m: usize) {
    for _ in 0..4 {
        for i in 1..m - 1 {
            for j in 1..m - 1 {
                for k in 1..m - 1 {
                    let plane = m * m;
                    let p = i * plane + j * m + k;
                    let center = x[p];
                    let mid = 2.0 * center;
                    let a = x[p + plane] - mid + x[p - plane];
                    let b = x[p + m] - mid + x[p - m];
                    let c = x[p + 1] - mid + x[p - 1];
                    y[p] = 0.125 * a + 0.125 * b + 0.125 * c + center
                }
            }
        }
        for i in 1..m - 1 {
            for j in 1..m - 1 {
                for k in 1..m - 1 {
                    let plane = m * m;
                    let p = i * plane + j * m + k;
                    let center = y[p];
                    let mid = 2.0 * center;
                    let a = y[p + plane] - mid + y[p - plane];
                    let b = y[p + m] - mid + y[p - m];
                    let c = y[p + 1] - mid + y[p - 1];
                    x[p] = 0.125 * a + 0.125 * b + 0.125 * c + center
                }
            }
        }
    }
}

fn in_place_average(x: &mut [F], m: usize) {
    for _ in 0..4 {
        for i in 1..m - 1 {
            for j in 1..m - 1 {
                let p = i * m + j;
                let top = p - m;
                let bottom = p + m;
                x[p] = (x[top - 1]
                    + x[top]
                    + x[top + 1]
                    + x[p - 1]
                    + x[p]
                    + x[p + 1]
                    + x[bottom - 1]
                    + x[bottom]
                    + x[bottom + 1])
                    / 9.0
            }
        }
    }
}

fn field_evolution(x: &mut [F], y: &mut [F], z: &mut [F], u: &[F], m: usize) {
    for tick in 0..4 {
        for j in 0..m {
            y[j] = u[tick]
        }
        for i in 1..m {
            for j in 0..m {
                let p = i * m + j;
                y[p] -= 0.5 * (z[p] - z[p - m])
            }
        }
        for i in 0..m {
            for j in 1..m {
                let p = i * m + j;
                x[p] -= 0.5 * (z[p] - z[p - 1])
            }
        }
        for i in 0..m - 1 {
            for j in 0..m - 1 {
                let p = i * m + j;
                z[p] -= 0.7 * (x[p + 1] - x[p] + y[p + m] - y[p])
            }
        }
    }
}

fn implicit_sweeps(x: &mut [F], y: &mut [F], z: &mut [F], u: &mut [F], m: usize) {
    let width: F = (m) as F;
    let cell = 1.0 / width;
    let vertical = -0.25 / (cell * cell);
    let horizontal = vertical * 0.5;
    for _ in 0..4 {
        for i in 1..m - 1 {
            let offset = i * m;
            let start = i;
            y[start] = 1.0;
            z[offset] = 0.0;
            u[offset] = 1.0;
            for j in 1..m - 1 {
                let pos = offset + j;
                let p = start + j * m;
                let divisor = vertical * z[pos - 1] + 1.0 - 2.0 * vertical;
                z[pos] = -vertical / divisor;
                let cross = -horizontal * x[p - 1] + (1.0 + 2.0 * horizontal) * x[p]
                    - horizontal * x[p + 1];
                u[pos] = (cross - vertical * u[pos - 1]) / divisor
            }
            y[start + (m - 1) * m] = 1.0;
            for back in 1..m - 1 {
                let j = m - 1 - back;
                let p = start + j * m;
                y[p] = z[offset + j] * y[p + m] + u[offset + j]
            }
        }
        for i in 1..m - 1 {
            let offset = i * m;
            let start = offset;
            x[start] = 1.0;
            z[offset] = 0.0;
            u[offset] = 1.0;
            for j in 1..m - 1 {
                let pos = offset + j;
                let p = start + j * 1;
                let divisor = horizontal * z[pos - 1] + 1.0 - 2.0 * horizontal;
                z[pos] = -horizontal / divisor;
                let cross =
                    -vertical * y[p - m] + (1.0 + 2.0 * vertical) * y[p] - vertical * y[p + m];
                u[pos] = (cross - horizontal * u[pos - 1]) / divisor
            }
            x[start + (m - 1) * 1] = 1.0;
            for back in 1..m - 1 {
                let j = m - 1 - back;
                let p = start + j * 1;
                x[p] = z[offset + j] * x[p + 1] + u[offset + j]
            }
        }
    }
}

fn recursive_blur(x: &mut [F], y: &[F], z: &mut [F], u: &mut [F], m: usize) {
    let shrink: F = 0.7788007830714049;
    let lag: F = -0.6065306597126334;
    let feedback: F = 0.8408964152537145;
    let alpha = (1.0 - shrink) * (1.0 - shrink) / (1.0 + 0.5 * shrink - 1.6487212707001282);
    let past = alpha * shrink * (-0.75);
    let future = alpha * shrink * 1.25;
    let second = alpha * lag;
    for i in 0..m {
        let mut last: F = 0.0;
        let mut recent: F = 0.0;
        let mut old: F = 0.0;
        for j in 0..m {
            let p = i * m + j * 1;
            let sample = y[p];
            let result = alpha * sample + past * last + feedback * recent + lag * old;
            last = sample;
            old = recent;
            recent = result;
            z[p] = result
        }
    }
    for i in 0..m {
        let mut near: F = 0.0;
        let mut far: F = 0.0;
        let mut recent: F = 0.0;
        let mut old: F = 0.0;
        for j in 0..m {
            let p = i * m + (m - 1 - j) * 1;
            let result = future * near + second * far + feedback * recent + lag * old;
            far = near;
            near = y[p];
            old = recent;
            recent = result;
            u[p] = result
        }
    }
    for i in 0..m {
        for j in 0..m {
            let p = i * m + j;
            x[p] = z[p] + u[p]
        }
    }
    for i in 0..m {
        let mut last: F = 0.0;
        let mut recent: F = 0.0;
        let mut old: F = 0.0;
        for j in 0..m {
            let p = i + j * m;
            let sample = x[p];
            let result = alpha * sample + past * last + feedback * recent + lag * old;
            last = sample;
            old = recent;
            recent = result;
            z[p] = result
        }
    }
    for i in 0..m {
        let mut near: F = 0.0;
        let mut far: F = 0.0;
        let mut recent: F = 0.0;
        let mut old: F = 0.0;
        for j in 0..m {
            let p = i + (m - 1 - j) * m;
            let result = future * near + second * far + feedback * recent + lag * old;
            far = near;
            near = x[p];
            old = recent;
            recent = result;
            u[p] = result
        }
    }
    for i in 0..m {
        for j in 0..m {
            let p = i * m + j;
            x[p] = z[p] + u[p]
        }
    }
}
