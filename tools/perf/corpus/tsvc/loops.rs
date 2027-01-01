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
        _ => unreachable!(),
    }
}
pub fn bench(id: usize, dim: usize, rounds: usize, mask: usize) -> (u64, u64) {
    let n = if dim <= 128 { dim * dim } else { dim };
    let idx: Vec<_> = (0..n).map(|i| (i * 37 + 13) % n).collect();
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
    let mut buf = base.clone();
    let mut ns = 0;
    let mut digest = 14695981039346656037u64;
    for round in 0..rounds {
        let k = round % n;
        base.x.swap(k, (k + 1) % n);
        base.y.swap(k, (k + 1) % n);
        if mask & 1 == 0 {
            buf.x.swap(k, (k + 1) % n);
        }
        if mask & 2 == 0 {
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
