use std::time::Instant;

fn next(s: u64) -> u64 {
    let a = s ^ (s << 13);
    let b = a ^ (a >> 7);
    b ^ (b << 17)
}

type Kernel<S, B, T> = fn(&[S], &[B], &[usize], &mut [T], usize) -> u64;

#[inline(never)]
fn paired<S, B, T: Copy>(
    rounds: u64,
    kernel: Kernel<S, B, T>,
    input: fn(u64) -> S,
    right: fn(u64) -> B,
    initial: fn(u64) -> T,
    bits: fn(T) -> u64,
    marker: u64,
    n: usize,
) -> (u64, u64) {
    let mut a = Vec::with_capacity(n * 4);
    let mut b = Vec::with_capacity(n * 2);
    let mut z = Vec::with_capacity(n * 4 + 1);
    let mut ix = Vec::with_capacity(n);
    let mut seed = 739;
    for _ in 0..n * 4 {
        seed = next(seed);
        a.push(input((seed >> 32) % 126 + 1));
        z.push(initial((seed >> 24) % 126 + 1));
    }
    z.push(initial(17));
    for i in 0..n {
        seed = next(seed);
        b.push(right((seed >> 32) % 126 + 1));
        ix.push((37 * i) % n);
    }
    for _ in 0..n {
        seed = next(seed);
        b.push(right((seed >> 32) % 126 + 1));
    }
    a[n - 1] = input(marker);
    let mut h = 17u64;
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = input((r & 31) * 2 + 1);
        z[n] = initial(r & 63);
        let v = kernel(&a, &b, &ix, &mut z, n);
        h = h
            .wrapping_mul(31)
            .wrapping_add(v ^ bits(z[r as usize & (n - 1)]));
    }
    let elapsed = start.elapsed().as_nanos() as u64;
    for x in z {
        h = h.wrapping_mul(31).wrapping_add(bits(x));
    }
    (elapsed * 1000 / (rounds * n as u64), h)
}

fn run<S, T: Copy>(
    rounds: u64,
    kernel: Kernel<S, S, T>,
    input: fn(u64) -> S,
    initial: fn(u64) -> T,
    bits: fn(T) -> u64,
    marker: u64,
    n: usize,
) -> (u64, u64) {
    paired(rounds, kernel, input, input, initial, bits, marker, n)
}

fn to_f32(x: u64) -> f32 {
    x as f32
}
fn bits_f32(x: f32) -> u64 {
    x.to_bits() as u64
}
fn factor_f32(x: u64) -> f32 {
    if (x & 1) == 1 {
        -1.0f32
    } else {
        1.0f32
    }
}
fn to_f64(x: u64) -> f64 {
    x as f64
}
fn bits_f64(x: f64) -> u64 {
    x.to_bits() as u64
}
fn to_i16(x: u64) -> i16 {
    x.wrapping_mul(13) as i16
}
fn bits_i16(x: i16) -> u64 {
    x as u64
}
fn to_i32(x: u64) -> i32 {
    x.wrapping_mul(13) as i32
}
fn bits_i32(x: i32) -> u64 {
    x as u64
}
fn to_i64(x: u64) -> i64 {
    x.wrapping_mul(13) as i64
}
fn bits_i64(x: i64) -> u64 {
    x as u64
}
fn to_i8(x: u64) -> i8 {
    x.wrapping_mul(13) as i8
}
fn bits_i8(x: i8) -> u64 {
    x as u64
}
fn to_u16(x: u64) -> u16 {
    x as u16
}
fn bits_u16(x: u16) -> u64 {
    x as u64
}
fn to_u32(x: u64) -> u32 {
    x as u32
}
fn bits_u32(x: u32) -> u64 {
    x as u64
}
fn factor_u32(x: u64) -> u32 {
    (x | 1) as u32
}
fn to_u64(x: u64) -> u64 {
    x
}
fn high_bits(x: u64) -> u64 {
    x << 56
}
fn bits_u64(x: u64) -> u64 {
    x
}
fn to_u8(x: u64) -> u8 {
    x as u8
}
fn bits_u8(x: u8) -> u64 {
    x as u64
}
fn factor_u8(x: u64) -> u8 {
    (x | 1) as u8
}

#[inline(never)]
fn find_index_u32_u64_early_data(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    _z: &mut [u64],
    n: usize,
) -> u64 {
    for i in 0..n {
        if a[i] > 126u32 {
            return i as u64;
        }
    }
    n as u64
}

#[inline(never)]
fn add_map_u32_fixed(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn add_map_u32_runtime(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u32], n: usize) -> u64 {
    for i in 0..n {
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn find_index_u8_u64_early_data(
    a: &[u8],
    _b: &[u8],
    _ix: &[usize],
    _z: &mut [u64],
    n: usize,
) -> u64 {
    for i in 0..n {
        if a[i] > 126u8 {
            return i as u64;
        }
    }
    n as u64
}

#[inline(never)]
fn add_fold_u32_runtime(a: &[u32], _b: &[u32], _ix: &[usize], _z: &mut [u32], n: usize) -> u64 {
    let mut v = 0u32;
    for i in 0..n {
        let x: u32 = a[i];
        v = v.wrapping_add(x);
    }
    bits_u32(v)
}

#[inline(never)]
fn copy_map_u32_runtime(a: &[u32], _b: &[u32], _ix: &[usize], z: &mut [u32], n: usize) -> u64 {
    for i in 0..n {
        let x: u32 = a[i];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn copy_map_u32_fixed(a: &[u32], _b: &[u32], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn add_fold_u32_fixed(a: &[u32], _b: &[u32], _ix: &[usize], _z: &mut [u32], _n: usize) -> u64 {
    let mut v = 0u32;
    for i in 0..8192 {
        let x: u32 = a[i];
        v = v.wrapping_add(x);
    }
    bits_u32(v)
}

#[inline(never)]
fn add_map_f32_fixed(a: &[f32], b: &[f32], _ix: &[usize], z: &mut [f32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: f32 = a[i];
        let y: f32 = b[i];
        z[i] = x + y;
    }
    0
}

#[inline(never)]
fn add_fold_f32_fixed(a: &[f32], _b: &[f32], _ix: &[usize], _z: &mut [f32], _n: usize) -> u64 {
    let mut v = 0.0f32;
    for i in 0..8192 {
        let x: f32 = a[i];
        v = v + x;
    }
    bits_f32(v)
}

#[inline(never)]
fn find_index_u32_u64_sentinel_data(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    _z: &mut [u64],
    n: usize,
) -> u64 {
    for i in 0..n {
        if a[i] == 0u32 {
            return i as u64;
        }
    }
    n as u64
}

#[inline(never)]
fn find_index_u16_u64_early_data(
    a: &[u16],
    _b: &[u16],
    _ix: &[usize],
    _z: &mut [u64],
    n: usize,
) -> u64 {
    for i in 0..n {
        if a[i] > 126u16 {
            return i as u64;
        }
    }
    n as u64
}

#[inline(never)]
fn madd_fold_u8_u32_fixed(a: &[u8], b: &[u8], _ix: &[usize], _z: &mut [u32], _n: usize) -> u64 {
    let mut v = 0u32;
    for i in 0..8192 {
        let x: u32 = a[i] as u32;
        let y: u32 = b[i] as u32;
        v = v.wrapping_add(x.wrapping_mul(y));
    }
    bits_u32(v)
}

#[inline(never)]
fn add_map_u8_fixed(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u8], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u8 = a[i];
        let y: u8 = b[i];
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn select_fold_u32_conditional_runtime(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    _z: &mut [u32],
    n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..n {
        let x: u32 = a[i];
        v = if x > 63u32 { x } else { v };
    }
    bits_u32(v)
}

#[inline(never)]
fn add_fold_f32_runtime(a: &[f32], _b: &[f32], _ix: &[usize], _z: &mut [f32], n: usize) -> u64 {
    let mut v = 0.0f32;
    for i in 0..n {
        let x: f32 = a[i];
        v = v + x;
    }
    bits_f32(v)
}

#[inline(never)]
fn madd_fold_u8_u32_runtime(a: &[u8], b: &[u8], _ix: &[usize], _z: &mut [u32], n: usize) -> u64 {
    let mut v = 0u32;
    for i in 0..n {
        let x: u32 = a[i] as u32;
        let y: u32 = b[i] as u32;
        v = v.wrapping_add(x.wrapping_mul(y));
    }
    bits_u32(v)
}

#[inline(never)]
fn madd_map_f32_fixed(a: &[f32], b: &[f32], _ix: &[usize], z: &mut [f32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: f32 = a[i];
        let y: f32 = b[i];
        z[i] = z[i] + x * y;
    }
    0
}

#[inline(never)]
fn add_map_u32_batch(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x.wrapping_add(y);
        let i = j * 4 + 1;
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x.wrapping_add(y);
        let i = j * 4 + 2;
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x.wrapping_add(y);
        let i = j * 4 + 3;
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn find_index_f32_u64_early_data(
    a: &[f32],
    _b: &[f32],
    _ix: &[usize],
    _z: &mut [u64],
    n: usize,
) -> u64 {
    for i in 0..n {
        if a[i] > 126.0f32 {
            return i as u64;
        }
    }
    n as u64
}

#[inline(never)]
fn add_map_u8_runtime(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u8], n: usize) -> u64 {
    for i in 0..n {
        let x: u8 = a[i];
        let y: u8 = b[i];
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn select_fold_u64_conditional_runtime(
    a: &[u64],
    _b: &[u64],
    _ix: &[usize],
    _z: &mut [u64],
    n: usize,
) -> u64 {
    let mut v = 0u64;
    for i in 0..n {
        let x: u64 = a[i];
        v = if x > 63u64 { x } else { v };
    }
    bits_u64(v)
}

#[inline(never)]
fn select_fold_u32_conditional_fixed(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    _z: &mut [u32],
    _n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..8192 {
        let x: u32 = a[i];
        v = if x > 63u32 { x } else { v };
    }
    bits_u32(v)
}

#[inline(never)]
fn find_index_u8_u64_sentinel_data(
    a: &[u8],
    _b: &[u8],
    _ix: &[usize],
    _z: &mut [u64],
    n: usize,
) -> u64 {
    for i in 0..n {
        if a[i] == 0u8 {
            return i as u64;
        }
    }
    n as u64
}

#[inline(never)]
fn add_fold_f64_fixed(a: &[f64], _b: &[f64], _ix: &[usize], _z: &mut [f64], _n: usize) -> u64 {
    let mut v = 0.0f64;
    for i in 0..8192 {
        let x: f64 = a[i];
        v = v + x;
    }
    bits_f64(v)
}

#[inline(never)]
fn madd_map_f32_batch(a: &[f32], b: &[f32], _ix: &[usize], z: &mut [f32], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: f32 = a[i];
        let y: f32 = b[i];
        z[i] = z[i] + x * y;
        let i = j * 4 + 1;
        let x: f32 = a[i];
        let y: f32 = b[i];
        z[i] = z[i] + x * y;
        let i = j * 4 + 2;
        let x: f32 = a[i];
        let y: f32 = b[i];
        z[i] = z[i] + x * y;
        let i = j * 4 + 3;
        let x: f32 = a[i];
        let y: f32 = b[i];
        z[i] = z[i] + x * y;
    }
    0
}

#[inline(never)]
fn add_map_f64_fixed(a: &[f64], b: &[f64], _ix: &[usize], z: &mut [f64], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: f64 = a[i];
        let y: f64 = b[i];
        z[i] = x + y;
    }
    0
}

#[inline(never)]
fn copy_map_u8_runtime(a: &[u8], _b: &[u8], _ix: &[usize], z: &mut [u8], n: usize) -> u64 {
    for i in 0..n {
        let x: u8 = a[i];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn madd_fold_f32_fixed(a: &[f32], b: &[f32], _ix: &[usize], _z: &mut [f32], _n: usize) -> u64 {
    let mut v = 0.0f32;
    for i in 0..8192 {
        let x: f32 = a[i];
        let y: f32 = b[i];
        v = v + x * y;
    }
    bits_f32(v)
}

#[inline(never)]
fn madd_map_f64_batch(a: &[f64], b: &[f64], _ix: &[usize], z: &mut [f64], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: f64 = a[i];
        let y: f64 = b[i];
        z[i] = z[i] + x * y;
        let i = j * 4 + 1;
        let x: f64 = a[i];
        let y: f64 = b[i];
        z[i] = z[i] + x * y;
        let i = j * 4 + 2;
        let x: f64 = a[i];
        let y: f64 = b[i];
        z[i] = z[i] + x * y;
        let i = j * 4 + 3;
        let x: f64 = a[i];
        let y: f64 = b[i];
        z[i] = z[i] + x * y;
    }
    0
}

#[inline(never)]
fn copy_map_u8_fixed(a: &[u8], _b: &[u8], _ix: &[usize], z: &mut [u8], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u8 = a[i];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn mul_map_f32_fixed(a: &[f32], b: &[f32], _ix: &[usize], z: &mut [f32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: f32 = a[i];
        let y: f32 = b[i];
        z[i] = x * y;
    }
    0
}

#[inline(never)]
fn add_map_u64_fixed(a: &[u64], b: &[u64], _ix: &[usize], z: &mut [u64], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u64 = a[i];
        let y: u64 = b[i];
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn select_fold_f32_conditional_runtime(
    a: &[f32],
    _b: &[f32],
    _ix: &[usize],
    _z: &mut [f32],
    n: usize,
) -> u64 {
    let mut v = 0.0f32;
    for i in 0..n {
        let x: f32 = a[i];
        v = if x > 63.0f32 { x } else { v };
    }
    bits_f32(v)
}

#[inline(never)]
fn add_fold_u64_runtime(a: &[u64], _b: &[u64], _ix: &[usize], _z: &mut [u64], n: usize) -> u64 {
    let mut v = 0u64;
    for i in 0..n {
        let x: u64 = a[i];
        v = v.wrapping_add(x);
    }
    bits_u64(v)
}

#[inline(never)]
fn madd_map_f64_fixed(a: &[f64], b: &[f64], _ix: &[usize], z: &mut [f64], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: f64 = a[i];
        let y: f64 = b[i];
        z[i] = z[i] + x * y;
    }
    0
}

#[inline(never)]
fn add_map_u32_stride2_fixed(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i * 2];
        let y: u32 = b[i];
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn add_map_f32_batch(a: &[f32], b: &[f32], _ix: &[usize], z: &mut [f32], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: f32 = a[i];
        let y: f32 = b[i];
        z[i] = x + y;
        let i = j * 4 + 1;
        let x: f32 = a[i];
        let y: f32 = b[i];
        z[i] = x + y;
        let i = j * 4 + 2;
        let x: f32 = a[i];
        let y: f32 = b[i];
        z[i] = x + y;
        let i = j * 4 + 3;
        let x: f32 = a[i];
        let y: f32 = b[i];
        z[i] = x + y;
    }
    0
}

#[inline(never)]
fn add_map_u16_fixed(a: &[u16], b: &[u16], _ix: &[usize], z: &mut [u16], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u16 = a[i];
        let y: u16 = b[i];
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn mul_map_f32_runtime(a: &[f32], b: &[f32], _ix: &[usize], z: &mut [f32], n: usize) -> u64 {
    for i in 0..n {
        let x: f32 = a[i];
        let y: f32 = b[i];
        z[i] = x * y;
    }
    0
}

#[inline(never)]
fn add_map_u32_conditional_fixed(
    a: &[u32],
    b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        if a[i] > 63u32 {
            let x: u32 = a[i];
            let y: u32 = b[i];
            z[i] = x.wrapping_add(y);
        }
    }
    0
}

#[inline(never)]
fn find_index_u64_early_data(
    a: &[u64],
    _b: &[u64],
    _ix: &[usize],
    _z: &mut [u64],
    n: usize,
) -> u64 {
    for i in 0..n {
        if a[i] > 126u64 {
            return i as u64;
        }
    }
    n as u64
}

#[inline(never)]
fn max_fold_f32_conditional_runtime(
    a: &[f32],
    _b: &[f32],
    _ix: &[usize],
    _z: &mut [f32],
    n: usize,
) -> u64 {
    let mut v = 0.0f32;
    for i in 0..n {
        let x: f32 = a[i];
        v = if x > v { x } else { v };
    }
    bits_f32(v)
}

#[inline(never)]
fn add_map_u32_conditional_runtime(
    a: &[u32],
    b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    n: usize,
) -> u64 {
    for i in 0..n {
        if a[i] > 63u32 {
            let x: u32 = a[i];
            let y: u32 = b[i];
            z[i] = x.wrapping_add(y);
        }
    }
    0
}

#[inline(never)]
fn madd_map_f32_conditional_fixed(
    a: &[f32],
    b: &[f32],
    _ix: &[usize],
    z: &mut [f32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        if a[i] > 63.0f32 {
            let x: f32 = a[i];
            let y: f32 = b[i];
            z[i] = z[i] + x * y;
        }
    }
    0
}

#[inline(never)]
fn add_map_u32_overlap_fixed(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i];
        let y: u32 = z[i + 1];
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn add_map_f64_batch(a: &[f64], b: &[f64], _ix: &[usize], z: &mut [f64], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: f64 = a[i];
        let y: f64 = b[i];
        z[i] = x + y;
        let i = j * 4 + 1;
        let x: f64 = a[i];
        let y: f64 = b[i];
        z[i] = x + y;
        let i = j * 4 + 2;
        let x: f64 = a[i];
        let y: f64 = b[i];
        z[i] = x + y;
        let i = j * 4 + 3;
        let x: f64 = a[i];
        let y: f64 = b[i];
        z[i] = x + y;
    }
    0
}

#[inline(never)]
fn max_fold_u32_conditional_runtime(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    _z: &mut [u32],
    n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..n {
        let x: u32 = a[i];
        v = if x > v { x } else { v };
    }
    bits_u32(v)
}

#[inline(never)]
fn copy_map_u64_fixed(a: &[u64], _b: &[u64], _ix: &[usize], z: &mut [u64], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u64 = a[i];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn copy_map_u64_runtime(a: &[u64], _b: &[u64], _ix: &[usize], z: &mut [u64], n: usize) -> u64 {
    for i in 0..n {
        let x: u64 = a[i];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn add_fold_f64_runtime(a: &[f64], _b: &[f64], _ix: &[usize], _z: &mut [f64], n: usize) -> u64 {
    let mut v = 0.0f64;
    for i in 0..n {
        let x: f64 = a[i];
        v = v + x;
    }
    bits_f64(v)
}

#[inline(never)]
fn madd_map_f64_2d_fixed(a: &[f64], b: &[f64], _ix: &[usize], z: &mut [f64], _n: usize) -> u64 {
    for row in 0..8192 / 64 {
        for col in 0..64 {
            let i = row * 64 + col;
            let x: f64 = a[col * (8192 / 64) + row];
            let y: f64 = b[i];
            z[i] = z[i] + x * y;
        }
    }
    0
}

#[inline(never)]
fn find_index_f64_u64_early_data(
    a: &[f64],
    _b: &[f64],
    _ix: &[usize],
    _z: &mut [u64],
    n: usize,
) -> u64 {
    for i in 0..n {
        if a[i] > 126.0f64 {
            return i as u64;
        }
    }
    n as u64
}

#[inline(never)]
fn add_map_u32_early_runtime(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u32], n: usize) -> u64 {
    for i in 0..n {
        if a[i] > 126u32 {
            break;
        }
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn copy_map_u32_conditional_runtime(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    n: usize,
) -> u64 {
    for i in 0..n {
        if a[i] > 63u32 {
            let x: u32 = a[i];
            z[i] = x;
        }
    }
    0
}

#[inline(never)]
fn madd_map_u32_fixed(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = z[i].wrapping_add(x.wrapping_mul(y));
    }
    0
}

#[inline(never)]
fn add_map_f32_overlap_fixed(
    a: &[f32],
    _b: &[f32],
    _ix: &[usize],
    z: &mut [f32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: f32 = a[i];
        let y: f32 = z[i + 1];
        z[i] = x + y;
    }
    0
}

#[inline(never)]
fn madd_fold_f32_runtime(a: &[f32], b: &[f32], _ix: &[usize], _z: &mut [f32], n: usize) -> u64 {
    let mut v = 0.0f32;
    for i in 0..n {
        let x: f32 = a[i];
        let y: f32 = b[i];
        v = v + x * y;
    }
    bits_f32(v)
}

#[inline(never)]
fn madd_fold_f64_fixed(a: &[f64], b: &[f64], _ix: &[usize], _z: &mut [f64], _n: usize) -> u64 {
    let mut v = 0.0f64;
    for i in 0..8192 {
        let x: f64 = a[i];
        let y: f64 = b[i];
        v = v + x * y;
    }
    bits_f64(v)
}

#[inline(never)]
fn madd_map_f64_runtime(a: &[f64], b: &[f64], _ix: &[usize], z: &mut [f64], n: usize) -> u64 {
    for i in 0..n {
        let x: f64 = a[i];
        let y: f64 = b[i];
        z[i] = z[i] + x * y;
    }
    0
}

#[inline(never)]
fn copy_map_u32_batch(a: &[u32], _b: &[u32], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: u32 = a[i];
        z[i] = x;
        let i = j * 4 + 1;
        let x: u32 = a[i];
        z[i] = x;
        let i = j * 4 + 2;
        let x: u32 = a[i];
        z[i] = x;
        let i = j * 4 + 3;
        let x: u32 = a[i];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn madd_map_u32_batch(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = z[i].wrapping_add(x.wrapping_mul(y));
        let i = j * 4 + 1;
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = z[i].wrapping_add(x.wrapping_mul(y));
        let i = j * 4 + 2;
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = z[i].wrapping_add(x.wrapping_mul(y));
        let i = j * 4 + 3;
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = z[i].wrapping_add(x.wrapping_mul(y));
    }
    0
}

#[inline(never)]
fn madd_map_u32_runtime(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u32], n: usize) -> u64 {
    for i in 0..n {
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = z[i].wrapping_add(x.wrapping_mul(y));
    }
    0
}

#[inline(never)]
fn select_map_u32_conditional_runtime(
    a: &[u32],
    b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    n: usize,
) -> u64 {
    for i in 0..n {
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = if x > 63u32 { x } else { y };
    }
    0
}

#[inline(never)]
fn add_map_f32_runtime(a: &[f32], b: &[f32], _ix: &[usize], z: &mut [f32], n: usize) -> u64 {
    for i in 0..n {
        let x: f32 = a[i];
        let y: f32 = b[i];
        z[i] = x + y;
    }
    0
}

#[inline(never)]
fn add_map_f64_runtime(a: &[f64], b: &[f64], _ix: &[usize], z: &mut [f64], n: usize) -> u64 {
    for i in 0..n {
        let x: f64 = a[i];
        let y: f64 = b[i];
        z[i] = x + y;
    }
    0
}

#[inline(never)]
fn mul_map_f64_batch(a: &[f64], b: &[f64], _ix: &[usize], z: &mut [f64], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: f64 = a[i];
        let y: f64 = b[i];
        z[i] = x * y;
        let i = j * 4 + 1;
        let x: f64 = a[i];
        let y: f64 = b[i];
        z[i] = x * y;
        let i = j * 4 + 2;
        let x: f64 = a[i];
        let y: f64 = b[i];
        z[i] = x * y;
        let i = j * 4 + 3;
        let x: f64 = a[i];
        let y: f64 = b[i];
        z[i] = x * y;
    }
    0
}

#[inline(never)]
fn mul_map_f64_fixed(a: &[f64], b: &[f64], _ix: &[usize], z: &mut [f64], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: f64 = a[i];
        let y: f64 = b[i];
        z[i] = x * y;
    }
    0
}

#[inline(never)]
fn madd_fold_u32_fixed(a: &[u32], b: &[u32], _ix: &[usize], _z: &mut [u32], _n: usize) -> u64 {
    let mut v = 0u32;
    for i in 0..8192 {
        let x: u32 = a[i];
        let y: u32 = b[i];
        v = v.wrapping_add(x.wrapping_mul(y));
    }
    bits_u32(v)
}

#[inline(never)]
fn max_fold_u32_conditional_fixed(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    _z: &mut [u32],
    _n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..8192 {
        let x: u32 = a[i];
        v = if x > v { x } else { v };
    }
    bits_u32(v)
}

#[inline(never)]
fn select_map_u32_conditional_fixed(
    a: &[u32],
    b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = if x > 63u32 { x } else { y };
    }
    0
}

#[inline(never)]
fn add_map_u64_runtime(a: &[u64], b: &[u64], _ix: &[usize], z: &mut [u64], n: usize) -> u64 {
    for i in 0..n {
        let x: u64 = a[i];
        let y: u64 = b[i];
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn madd_map_f32_runtime(a: &[f32], b: &[f32], _ix: &[usize], z: &mut [f32], n: usize) -> u64 {
    for i in 0..n {
        let x: f32 = a[i];
        let y: f32 = b[i];
        z[i] = z[i] + x * y;
    }
    0
}

#[inline(never)]
fn madd_fold_f64_runtime(a: &[f64], b: &[f64], _ix: &[usize], _z: &mut [f64], n: usize) -> u64 {
    let mut v = 0.0f64;
    for i in 0..n {
        let x: f64 = a[i];
        let y: f64 = b[i];
        v = v + x * y;
    }
    bits_f64(v)
}

#[inline(never)]
fn madd_fold_u16_u32_runtime(a: &[u16], b: &[u16], _ix: &[usize], _z: &mut [u32], n: usize) -> u64 {
    let mut v = 0u32;
    for i in 0..n {
        let x: u32 = a[i] as u32;
        let y: u32 = b[i] as u32;
        v = v.wrapping_add(x.wrapping_mul(y));
    }
    bits_u32(v)
}

#[inline(never)]
fn copy_map_u32_conditional_fixed(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        if a[i] > 63u32 {
            let x: u32 = a[i];
            z[i] = x;
        }
    }
    0
}

#[inline(never)]
fn min_fold_u32_conditional_runtime(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    _z: &mut [u32],
    n: usize,
) -> u64 {
    let mut v = 127u32;
    for i in 0..n {
        let x: u32 = a[i];
        v = if x < v { x } else { v };
    }
    bits_u32(v)
}

#[inline(never)]
fn madd_fold_f64_2d_fixed(a: &[f64], b: &[f64], _ix: &[usize], _z: &mut [f64], _n: usize) -> u64 {
    let mut v = 0.0f64;
    for row in 0..8192 / 64 {
        for col in 0..64 {
            let i = row * 64 + col;
            let x: f64 = a[col * (8192 / 64) + row];
            let y: f64 = b[i];
            v = v + x * y;
        }
    }
    bits_f64(v)
}

#[inline(never)]
fn mul_map_f64_runtime(a: &[f64], b: &[f64], _ix: &[usize], z: &mut [f64], n: usize) -> u64 {
    for i in 0..n {
        let x: f64 = a[i];
        let y: f64 = b[i];
        z[i] = x * y;
    }
    0
}

#[inline(never)]
fn madd_fold_u16_u32_fixed(a: &[u16], b: &[u16], _ix: &[usize], _z: &mut [u32], _n: usize) -> u64 {
    let mut v = 0u32;
    for i in 0..8192 {
        let x: u32 = a[i] as u32;
        let y: u32 = b[i] as u32;
        v = v.wrapping_add(x.wrapping_mul(y));
    }
    bits_u32(v)
}

#[inline(never)]
fn add_map_u32_reverse_fixed(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[8192 - 1 - i];
        let y: u32 = b[i];
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn mul_map_u32_batch(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x.wrapping_mul(y);
        let i = j * 4 + 1;
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x.wrapping_mul(y);
        let i = j * 4 + 2;
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x.wrapping_mul(y);
        let i = j * 4 + 3;
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x.wrapping_mul(y);
    }
    0
}

#[inline(never)]
fn mul_map_u32_runtime(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u32], n: usize) -> u64 {
    for i in 0..n {
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x.wrapping_mul(y);
    }
    0
}

#[inline(never)]
fn add_map_u64_batch(a: &[u64], b: &[u64], _ix: &[usize], z: &mut [u64], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: u64 = a[i];
        let y: u64 = b[i];
        z[i] = x.wrapping_add(y);
        let i = j * 4 + 1;
        let x: u64 = a[i];
        let y: u64 = b[i];
        z[i] = x.wrapping_add(y);
        let i = j * 4 + 2;
        let x: u64 = a[i];
        let y: u64 = b[i];
        z[i] = x.wrapping_add(y);
        let i = j * 4 + 3;
        let x: u64 = a[i];
        let y: u64 = b[i];
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn min_fold_u64_conditional_runtime(
    a: &[u64],
    _b: &[u64],
    _ix: &[usize],
    _z: &mut [u64],
    n: usize,
) -> u64 {
    let mut v = 127u64;
    for i in 0..n {
        let x: u64 = a[i];
        v = if x < v { x } else { v };
    }
    bits_u64(v)
}

#[inline(never)]
fn add_map_u8_u32_fixed(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i] as u32;
        let y: u32 = b[i] as u32;
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn copy_map_u8_batch(a: &[u8], _b: &[u8], _ix: &[usize], z: &mut [u8], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: u8 = a[i];
        z[i] = x;
        let i = j * 4 + 1;
        let x: u8 = a[i];
        z[i] = x;
        let i = j * 4 + 2;
        let x: u8 = a[i];
        z[i] = x;
        let i = j * 4 + 3;
        let x: u8 = a[i];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn add_fold_f32_2d_fixed(a: &[f32], _b: &[f32], _ix: &[usize], _z: &mut [f32], _n: usize) -> u64 {
    let mut v = 0.0f32;
    for row in 0..8192 / 64 {
        for col in 0..64 {
            let x: f32 = a[col * (8192 / 64) + row];
            v = v + x;
        }
    }
    bits_f32(v)
}

#[inline(never)]
fn madd_map_f32_overlap_fixed(
    a: &[f32],
    b: &[f32],
    _ix: &[usize],
    z: &mut [f32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: f32 = a[i];
        let y: f32 = b[i];
        z[i] = z[i + 1] + x * y;
    }
    0
}

#[inline(never)]
fn max_fold_f32_conditional_fixed(
    a: &[f32],
    _b: &[f32],
    _ix: &[usize],
    _z: &mut [f32],
    _n: usize,
) -> u64 {
    let mut v = 0.0f32;
    for i in 0..8192 {
        let x: f32 = a[i];
        v = if x > v { x } else { v };
    }
    bits_f32(v)
}

#[inline(never)]
fn min_fold_f32_conditional_runtime(
    a: &[f32],
    _b: &[f32],
    _ix: &[usize],
    _z: &mut [f32],
    n: usize,
) -> u64 {
    let mut v = 127.0f32;
    for i in 0..n {
        let x: f32 = a[i];
        v = if x < v { x } else { v };
    }
    bits_f32(v)
}

#[inline(never)]
fn copy_map_f64_batch(a: &[f64], _b: &[f64], _ix: &[usize], z: &mut [f64], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: f64 = a[i];
        z[i] = x;
        let i = j * 4 + 1;
        let x: f64 = a[i];
        z[i] = x;
        let i = j * 4 + 2;
        let x: f64 = a[i];
        z[i] = x;
        let i = j * 4 + 3;
        let x: f64 = a[i];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn copy_map_u32_overlap_fixed(
    _a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: u32 = z[i + 1];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn copy_map_f32_batch(a: &[f32], _b: &[f32], _ix: &[usize], z: &mut [f32], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: f32 = a[i];
        z[i] = x;
        let i = j * 4 + 1;
        let x: f32 = a[i];
        z[i] = x;
        let i = j * 4 + 2;
        let x: f32 = a[i];
        z[i] = x;
        let i = j * 4 + 3;
        let x: f32 = a[i];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn add_fold_u16_u32_fixed(a: &[u16], _b: &[u16], _ix: &[usize], _z: &mut [u32], _n: usize) -> u64 {
    let mut v = 0u32;
    for i in 0..8192 {
        let x: u32 = a[i] as u32;
        v = v.wrapping_add(x);
    }
    bits_u32(v)
}

#[inline(never)]
fn add_map_u32_2d_fixed(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for row in 0..8192 / 64 {
        for col in 0..64 {
            let i = row * 64 + col;
            let x: u32 = a[col * (8192 / 64) + row];
            let y: u32 = b[i];
            z[i] = x.wrapping_add(y);
        }
    }
    0
}

#[inline(never)]
fn add_map_u32_overlap_runtime(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    n: usize,
) -> u64 {
    for i in 0..n {
        let x: u32 = a[i];
        let y: u32 = z[i + 1];
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn copy_map_u32_2d_runtime(a: &[u32], _b: &[u32], _ix: &[usize], z: &mut [u32], n: usize) -> u64 {
    for row in 0..n / 64 {
        for col in 0..64 {
            let i = row * 64 + col;
            let x: u32 = a[col * (n / 64) + row];
            z[i] = x;
        }
    }
    0
}

#[inline(never)]
fn copy_map_u32_reverse_fixed(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[8192 - 1 - i];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn min_fold_u32_conditional_fixed(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    _z: &mut [u32],
    _n: usize,
) -> u64 {
    let mut v = 127u32;
    for i in 0..8192 {
        let x: u32 = a[i];
        v = if x < v { x } else { v };
    }
    bits_u32(v)
}

#[inline(never)]
fn shl_map_u32_fixed(a: &[u32], _b: &[u32], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i];
        z[i] = x.wrapping_shl(3);
    }
    0
}

#[inline(never)]
fn add_map_u64_stride2_fixed(a: &[u64], b: &[u64], _ix: &[usize], z: &mut [u64], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u64 = a[i * 2];
        let y: u64 = b[i];
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn find_index_u64_sentinel_data(
    a: &[u64],
    _b: &[u64],
    _ix: &[usize],
    _z: &mut [u64],
    n: usize,
) -> u64 {
    for i in 0..n {
        if a[i] == 0u64 {
            return i as u64;
        }
    }
    n as u64
}

#[inline(never)]
fn add_map_f32_2d_fixed(a: &[f32], b: &[f32], _ix: &[usize], z: &mut [f32], _n: usize) -> u64 {
    for row in 0..8192 / 64 {
        for col in 0..64 {
            let i = row * 64 + col;
            let x: f32 = a[col * (8192 / 64) + row];
            let y: f32 = b[i];
            z[i] = x + y;
        }
    }
    0
}

#[inline(never)]
fn madd_scan_f32_fixed(a: &[f32], b: &[f32], _ix: &[usize], z: &mut [f32], _n: usize) -> u64 {
    let mut v = 0.0f32;
    for i in 0..8192 {
        let x: f32 = a[i];
        let y: f32 = b[i];
        v = v + x * y;
        z[i] = v;
    }
    0
}

#[inline(never)]
fn copy_map_u16_fixed(a: &[u16], _b: &[u16], _ix: &[usize], z: &mut [u16], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u16 = a[i];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn add_map_u32_scatter_runtime(a: &[u32], b: &[u32], ix: &[usize], z: &mut [u32], n: usize) -> u64 {
    for i in 0..n {
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[ix[i]] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn add_map_u32_stride4_fixed(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i * 4];
        let y: u32 = b[i];
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn add_map_u64_early_runtime(a: &[u64], b: &[u64], _ix: &[usize], z: &mut [u64], n: usize) -> u64 {
    for i in 0..n {
        if a[i] > 126u64 {
            break;
        }
        let x: u64 = a[i];
        let y: u64 = b[i];
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn add_fold_u64_fixed(a: &[u64], _b: &[u64], _ix: &[usize], _z: &mut [u64], _n: usize) -> u64 {
    let mut v = 0u64;
    for i in 0..8192 {
        let x: u64 = a[i];
        v = v.wrapping_add(x);
    }
    bits_u64(v)
}

#[inline(never)]
fn max_fold_u64_conditional_runtime(
    a: &[u64],
    _b: &[u64],
    _ix: &[usize],
    _z: &mut [u64],
    n: usize,
) -> u64 {
    let mut v = 0u64;
    for i in 0..n {
        let x: u64 = a[i];
        v = if x > v { x } else { v };
    }
    bits_u64(v)
}

#[inline(never)]
fn add_fold_u8_u32_fixed(a: &[u8], _b: &[u8], _ix: &[usize], _z: &mut [u32], _n: usize) -> u64 {
    let mut v = 0u32;
    for i in 0..8192 {
        let x: u32 = a[i] as u32;
        v = v.wrapping_add(x);
    }
    bits_u32(v)
}

#[inline(never)]
fn select_map_u8_conditional_fixed(
    a: &[u8],
    b: &[u8],
    _ix: &[usize],
    z: &mut [u8],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: u8 = a[i];
        let y: u8 = b[i];
        z[i] = if x > 63u8 { x } else { y };
    }
    0
}

#[inline(never)]
fn copy_map_f32_runtime(a: &[f32], _b: &[f32], _ix: &[usize], z: &mut [f32], n: usize) -> u64 {
    for i in 0..n {
        let x: f32 = a[i];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn mul_map_f32_batch(a: &[f32], b: &[f32], _ix: &[usize], z: &mut [f32], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: f32 = a[i];
        let y: f32 = b[i];
        z[i] = x * y;
        let i = j * 4 + 1;
        let x: f32 = a[i];
        let y: f32 = b[i];
        z[i] = x * y;
        let i = j * 4 + 2;
        let x: f32 = a[i];
        let y: f32 = b[i];
        z[i] = x * y;
        let i = j * 4 + 3;
        let x: f32 = a[i];
        let y: f32 = b[i];
        z[i] = x * y;
    }
    0
}

#[inline(never)]
fn add_fold_f64_2d_fixed(a: &[f64], _b: &[f64], _ix: &[usize], _z: &mut [f64], _n: usize) -> u64 {
    let mut v = 0.0f64;
    for row in 0..8192 / 64 {
        for col in 0..64 {
            let x: f64 = a[col * (8192 / 64) + row];
            v = v + x;
        }
    }
    bits_f64(v)
}

#[inline(never)]
fn copy_map_f64_runtime(a: &[f64], _b: &[f64], _ix: &[usize], z: &mut [f64], n: usize) -> u64 {
    for i in 0..n {
        let x: f64 = a[i];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn add_map_u16_early_fixed(a: &[u16], b: &[u16], _ix: &[usize], z: &mut [u16], _n: usize) -> u64 {
    for i in 0..8192 {
        if a[i] > 126u16 {
            break;
        }
        let x: u16 = a[i];
        let y: u16 = b[i];
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn madd_fold_u16_u64_runtime(a: &[u16], b: &[u16], _ix: &[usize], _z: &mut [u64], n: usize) -> u64 {
    let mut v = 0u64;
    for i in 0..n {
        let x: u64 = a[i] as u64;
        let y: u64 = b[i] as u64;
        v = v.wrapping_add(x.wrapping_mul(y));
    }
    bits_u64(v)
}

#[inline(never)]
fn add_fold_u32_stride4_fixed(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    _z: &mut [u32],
    _n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..8192 {
        let x: u32 = a[i * 4];
        v = v.wrapping_add(x);
    }
    bits_u32(v)
}

#[inline(never)]
fn copy_map_u32_gather_runtime(
    a: &[u32],
    _b: &[u32],
    ix: &[usize],
    z: &mut [u32],
    n: usize,
) -> u64 {
    for i in 0..n {
        let x: u32 = a[ix[i]];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn copy_map_u32_overlap_runtime(
    _a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    n: usize,
) -> u64 {
    for i in 0..n {
        let x: u32 = z[i + 1];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn madd_fold_u32_2d_fixed(a: &[u32], b: &[u32], _ix: &[usize], _z: &mut [u32], _n: usize) -> u64 {
    let mut v = 0u32;
    for row in 0..8192 / 64 {
        for col in 0..64 {
            let i = row * 64 + col;
            let x: u32 = a[col * (8192 / 64) + row];
            let y: u32 = b[i];
            v = v.wrapping_add(x.wrapping_mul(y));
        }
    }
    bits_u32(v)
}

#[inline(never)]
fn madd_fold_u32_runtime(a: &[u32], b: &[u32], _ix: &[usize], _z: &mut [u32], n: usize) -> u64 {
    let mut v = 0u32;
    for i in 0..n {
        let x: u32 = a[i];
        let y: u32 = b[i];
        v = v.wrapping_add(x.wrapping_mul(y));
    }
    bits_u32(v)
}

#[inline(never)]
fn select_map_u32_conditional_batch(
    a: &[u32],
    b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    _n: usize,
) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = if x > 63u32 { x } else { y };
        let i = j * 4 + 1;
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = if x > 63u32 { x } else { y };
        let i = j * 4 + 2;
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = if x > 63u32 { x } else { y };
        let i = j * 4 + 3;
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = if x > 63u32 { x } else { y };
    }
    0
}

#[inline(never)]
fn sub_map_u32_batch(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x.wrapping_sub(y);
        let i = j * 4 + 1;
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x.wrapping_sub(y);
        let i = j * 4 + 2;
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x.wrapping_sub(y);
        let i = j * 4 + 3;
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x.wrapping_sub(y);
    }
    0
}

#[inline(never)]
fn select_fold_u64_reverse_conditional_fixed(
    a: &[u64],
    _b: &[u64],
    _ix: &[usize],
    _z: &mut [u64],
    _n: usize,
) -> u64 {
    let mut v = 0u64;
    for i in 0..8192 {
        let x: u64 = a[8192 - 1 - i];
        v = if x > 63u64 { x } else { v };
    }
    bits_u64(v)
}

#[inline(never)]
fn add_fold_u8_u32_runtime(a: &[u8], _b: &[u8], _ix: &[usize], _z: &mut [u32], n: usize) -> u64 {
    let mut v = 0u32;
    for i in 0..n {
        let x: u32 = a[i] as u32;
        v = v.wrapping_add(x);
    }
    bits_u32(v)
}

#[inline(never)]
fn madd_map_u8_runtime(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u8], n: usize) -> u64 {
    for i in 0..n {
        let x: u8 = a[i];
        let y: u8 = b[i];
        z[i] = z[i].wrapping_add(x.wrapping_mul(y));
    }
    0
}

#[inline(never)]
fn max_map_f32_conditional_fixed(
    a: &[f32],
    b: &[f32],
    _ix: &[usize],
    z: &mut [f32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: f32 = a[i];
        let y: f32 = b[i];
        z[i] = if x > y { x } else { y };
    }
    0
}

#[inline(never)]
fn min_fold_f32_conditional_fixed(
    a: &[f32],
    _b: &[f32],
    _ix: &[usize],
    _z: &mut [f32],
    _n: usize,
) -> u64 {
    let mut v = 127.0f32;
    for i in 0..8192 {
        let x: f32 = a[i];
        v = if x < v { x } else { v };
    }
    bits_f32(v)
}

#[inline(never)]
fn mul_fold_f32_fixed(a: &[f32], _b: &[f32], _ix: &[usize], _z: &mut [f32], _n: usize) -> u64 {
    let mut v = 1.0f32;
    for i in 0..8192 {
        let x: f32 = a[i];
        v = v * x;
    }
    bits_f32(v)
}

#[inline(never)]
fn select_fold_f32_conditional_fixed(
    a: &[f32],
    _b: &[f32],
    _ix: &[usize],
    _z: &mut [f32],
    _n: usize,
) -> u64 {
    let mut v = 0.0f32;
    for i in 0..8192 {
        let x: f32 = a[i];
        v = if x > 63.0f32 { x } else { v };
    }
    bits_f32(v)
}

#[inline(never)]
fn copy_map_f64_fixed(a: &[f64], _b: &[f64], _ix: &[usize], z: &mut [f64], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: f64 = a[i];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn add_map_u16_early_runtime(a: &[u16], b: &[u16], _ix: &[usize], z: &mut [u16], n: usize) -> u64 {
    for i in 0..n {
        if a[i] > 126u16 {
            break;
        }
        let x: u16 = a[i];
        let y: u16 = b[i];
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn add_map_u32_stride2_runtime(
    a: &[u32],
    b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    n: usize,
) -> u64 {
    for i in 0..n {
        let x: u32 = a[i * 2];
        let y: u32 = b[i];
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn add_scan_u32_runtime(a: &[u32], _b: &[u32], _ix: &[usize], z: &mut [u32], n: usize) -> u64 {
    let mut v = 0u32;
    for i in 0..n {
        let x: u32 = a[i];
        v = v.wrapping_add(x);
        z[i] = v;
    }
    0
}

#[inline(never)]
fn copy_map_u32_2d_fixed(a: &[u32], _b: &[u32], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for row in 0..8192 / 64 {
        for col in 0..64 {
            let i = row * 64 + col;
            let x: u32 = a[col * (8192 / 64) + row];
            z[i] = x;
        }
    }
    0
}

#[inline(never)]
fn copy_map_u32_stride2_fixed(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i * 2];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn copy_map_u32_stride4_fixed(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i * 4];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn udiv_map_u32_batch(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x / y;
        let i = j * 4 + 1;
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x / y;
        let i = j * 4 + 2;
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x / y;
        let i = j * 4 + 3;
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x / y;
    }
    0
}

#[inline(never)]
fn add_map_u32_u8_fixed(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u8], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = (x.wrapping_add(y)) as u8;
    }
    0
}

#[inline(never)]
fn select_fold_u64_conditional_fixed(
    a: &[u64],
    _b: &[u64],
    _ix: &[usize],
    _z: &mut [u64],
    _n: usize,
) -> u64 {
    let mut v = 0u64;
    for i in 0..8192 {
        let x: u64 = a[i];
        v = if x > 63u64 { x } else { v };
    }
    bits_u64(v)
}

#[inline(never)]
fn select_fold_u8_u32_conditional_runtime(
    a: &[u8],
    _b: &[u8],
    _ix: &[usize],
    _z: &mut [u32],
    n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..n {
        let x: u32 = a[i] as u32;
        v = if x > 63u32 { x } else { v };
    }
    bits_u32(v)
}

#[inline(never)]
fn lshr_map_u8_fixed(a: &[u8], _b: &[u8], _ix: &[usize], z: &mut [u8], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u8 = a[i];
        z[i] = x >> 3;
    }
    0
}

#[inline(never)]
fn add_scan_f32_fixed(a: &[f32], _b: &[f32], _ix: &[usize], z: &mut [f32], _n: usize) -> u64 {
    let mut v = 0.0f32;
    for i in 0..8192 {
        let x: f32 = a[i];
        v = v + x;
        z[i] = v;
    }
    0
}

#[inline(never)]
fn copy_map_f32_gather_fixed(a: &[f32], _b: &[f32], ix: &[usize], z: &mut [f32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: f32 = a[ix[i]];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn add_fold_u16_runtime(a: &[u16], _b: &[u16], _ix: &[usize], _z: &mut [u16], n: usize) -> u64 {
    let mut v = 0u16;
    for i in 0..n {
        let x: u16 = a[i];
        v = v.wrapping_add(x);
    }
    bits_u16(v)
}

#[inline(never)]
fn add_map_u16_batch(a: &[u16], b: &[u16], _ix: &[usize], z: &mut [u16], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: u16 = a[i];
        let y: u16 = b[i];
        z[i] = x.wrapping_add(y);
        let i = j * 4 + 1;
        let x: u16 = a[i];
        let y: u16 = b[i];
        z[i] = x.wrapping_add(y);
        let i = j * 4 + 2;
        let x: u16 = a[i];
        let y: u16 = b[i];
        z[i] = x.wrapping_add(y);
        let i = j * 4 + 3;
        let x: u16 = a[i];
        let y: u16 = b[i];
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn add_map_u16_u8_fixed(a: &[u16], b: &[u16], _ix: &[usize], z: &mut [u8], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u16 = a[i];
        let y: u16 = b[i];
        z[i] = (x.wrapping_add(y)) as u8;
    }
    0
}

#[inline(never)]
fn add_fold_u32_reverse_fixed(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    _z: &mut [u32],
    _n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..8192 {
        let x: u32 = a[8192 - 1 - i];
        v = v.wrapping_add(x);
    }
    bits_u32(v)
}

#[inline(never)]
fn add_fold_u32_early_runtime(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    _z: &mut [u32],
    n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..n {
        if a[i] > 126u32 {
            break;
        }
        let x: u32 = a[i];
        v = v.wrapping_add(x);
    }
    bits_u32(v)
}

#[inline(never)]
fn copy_map_u32_stride2_runtime(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    n: usize,
) -> u64 {
    for i in 0..n {
        let x: u32 = a[i * 2];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn copy_map_u32_early_fixed(a: &[u32], _b: &[u32], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for i in 0..8192 {
        if a[i] > 126u32 {
            break;
        }
        let x: u32 = a[i];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn mul_fold_u32_runtime(a: &[u32], _b: &[u32], _ix: &[usize], _z: &mut [u32], n: usize) -> u64 {
    let mut v = 1u32;
    for i in 0..n {
        let x: u32 = a[i];
        v = v.wrapping_mul(x);
    }
    bits_u32(v)
}

#[inline(never)]
fn mul_map_u32_fixed(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x.wrapping_mul(y);
    }
    0
}

#[inline(never)]
fn xor_fold_u32_runtime(a: &[u32], _b: &[u32], _ix: &[usize], _z: &mut [u32], n: usize) -> u64 {
    let mut v = 0u32;
    for i in 0..n {
        let x: u32 = a[i];
        v = v ^ x;
    }
    bits_u32(v)
}

#[inline(never)]
fn add_fold_u32_u64_runtime(a: &[u32], _b: &[u32], _ix: &[usize], _z: &mut [u64], n: usize) -> u64 {
    let mut v = 0u64;
    for i in 0..n {
        let x: u64 = a[i] as u64;
        v = v.wrapping_add(x);
    }
    bits_u64(v)
}

#[inline(never)]
fn select_fold_u64_u32_conditional_runtime(
    a: &[u64],
    _b: &[u64],
    _ix: &[usize],
    _z: &mut [u32],
    n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..n {
        let x: u32 = a[i] as u32;
        v = if x > 63u32 { x } else { v };
    }
    bits_u32(v)
}

#[inline(never)]
fn copy_map_u64_stride2_fixed(
    a: &[u64],
    _b: &[u64],
    _ix: &[usize],
    z: &mut [u64],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: u64 = a[i * 2];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn madd_fold_u8_u64_runtime(a: &[u8], b: &[u8], _ix: &[usize], _z: &mut [u64], n: usize) -> u64 {
    let mut v = 0u64;
    for i in 0..n {
        let x: u64 = a[i] as u64;
        let y: u64 = b[i] as u64;
        v = v.wrapping_add(x.wrapping_mul(y));
    }
    bits_u64(v)
}

#[inline(never)]
fn copy_map_f32_gather_runtime(
    a: &[f32],
    _b: &[f32],
    ix: &[usize],
    z: &mut [f32],
    n: usize,
) -> u64 {
    for i in 0..n {
        let x: f32 = a[ix[i]];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn copy_map_f32_conditional_fixed(
    a: &[f32],
    _b: &[f32],
    _ix: &[usize],
    z: &mut [f32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        if a[i] > 63.0f32 {
            let x: f32 = a[i];
            z[i] = x;
        }
    }
    0
}

#[inline(never)]
fn madd_map_f32_2d_fixed(a: &[f32], b: &[f32], _ix: &[usize], z: &mut [f32], _n: usize) -> u64 {
    for row in 0..8192 / 64 {
        for col in 0..64 {
            let i = row * 64 + col;
            let x: f32 = a[col * (8192 / 64) + row];
            let y: f32 = b[i];
            z[i] = z[i] + x * y;
        }
    }
    0
}

#[inline(never)]
fn mul_fold_f32_runtime(a: &[f32], _b: &[f32], _ix: &[usize], _z: &mut [f32], n: usize) -> u64 {
    let mut v = 1.0f32;
    for i in 0..n {
        let x: f32 = a[i];
        v = v * x;
    }
    bits_f32(v)
}

#[inline(never)]
fn sub_map_f32_batch(a: &[f32], b: &[f32], _ix: &[usize], z: &mut [f32], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: f32 = a[i];
        let y: f32 = b[i];
        z[i] = x - y;
        let i = j * 4 + 1;
        let x: f32 = a[i];
        let y: f32 = b[i];
        z[i] = x - y;
        let i = j * 4 + 2;
        let x: f32 = a[i];
        let y: f32 = b[i];
        z[i] = x - y;
        let i = j * 4 + 3;
        let x: f32 = a[i];
        let y: f32 = b[i];
        z[i] = x - y;
    }
    0
}

#[inline(never)]
fn add_map_f64_2d_fixed(a: &[f64], b: &[f64], _ix: &[usize], z: &mut [f64], _n: usize) -> u64 {
    for row in 0..8192 / 64 {
        for col in 0..64 {
            let i = row * 64 + col;
            let x: f64 = a[col * (8192 / 64) + row];
            let y: f64 = b[i];
            z[i] = x + y;
        }
    }
    0
}

#[inline(never)]
fn add_map_f64_stride2_fixed(a: &[f64], b: &[f64], _ix: &[usize], z: &mut [f64], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: f64 = a[i * 2];
        let y: f64 = b[i];
        z[i] = x + y;
    }
    0
}

#[inline(never)]
fn add_map_u16_runtime(a: &[u16], b: &[u16], _ix: &[usize], z: &mut [u16], n: usize) -> u64 {
    for i in 0..n {
        let x: u16 = a[i];
        let y: u16 = b[i];
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn shl_map_u16_batch(a: &[u16], _b: &[u16], _ix: &[usize], z: &mut [u16], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: u16 = a[i];
        z[i] = x.wrapping_shl(3);
        let i = j * 4 + 1;
        let x: u16 = a[i];
        z[i] = x.wrapping_shl(3);
        let i = j * 4 + 2;
        let x: u16 = a[i];
        z[i] = x.wrapping_shl(3);
        let i = j * 4 + 3;
        let x: u16 = a[i];
        z[i] = x.wrapping_shl(3);
    }
    0
}

#[inline(never)]
fn find_index_u16_u64_sentinel_data(
    a: &[u16],
    _b: &[u16],
    _ix: &[usize],
    _z: &mut [u64],
    n: usize,
) -> u64 {
    for i in 0..n {
        if a[i] == 0u16 {
            return i as u64;
        }
    }
    n as u64
}

#[inline(never)]
fn add_fold_u32_conditional_runtime(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    _z: &mut [u32],
    n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..n {
        if a[i] > 63u32 {
            let x: u32 = a[i];
            v = v.wrapping_add(x);
        }
    }
    bits_u32(v)
}

#[inline(never)]
fn and_map_u32_fixed(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x & y;
    }
    0
}

#[inline(never)]
fn copy_map_u32_gather_fixed(a: &[u32], _b: &[u32], ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[ix[i]];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn min_map_u32_conditional_runtime(
    a: &[u32],
    b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    n: usize,
) -> u64 {
    for i in 0..n {
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = if x < y { x } else { y };
    }
    0
}

#[inline(never)]
fn shl_map_u32_runtime(a: &[u32], _b: &[u32], _ix: &[usize], z: &mut [u32], n: usize) -> u64 {
    for i in 0..n {
        let x: u32 = a[i];
        z[i] = x.wrapping_shl(3);
    }
    0
}

#[inline(never)]
fn mul_map_u64_fixed(a: &[u64], b: &[u64], _ix: &[usize], z: &mut [u64], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u64 = a[i];
        let y: u64 = b[i];
        z[i] = x.wrapping_mul(y);
    }
    0
}

#[inline(never)]
fn select_map_u64_conditional_batch(
    a: &[u64],
    b: &[u64],
    _ix: &[usize],
    z: &mut [u64],
    _n: usize,
) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: u64 = a[i];
        let y: u64 = b[i];
        z[i] = if x > 63u64 { x } else { y };
        let i = j * 4 + 1;
        let x: u64 = a[i];
        let y: u64 = b[i];
        z[i] = if x > 63u64 { x } else { y };
        let i = j * 4 + 2;
        let x: u64 = a[i];
        let y: u64 = b[i];
        z[i] = if x > 63u64 { x } else { y };
        let i = j * 4 + 3;
        let x: u64 = a[i];
        let y: u64 = b[i];
        z[i] = if x > 63u64 { x } else { y };
    }
    0
}

#[inline(never)]
fn add_map_u64_u8_fixed(a: &[u64], b: &[u64], _ix: &[usize], z: &mut [u8], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u64 = a[i];
        let y: u64 = b[i];
        z[i] = (x.wrapping_add(y)) as u8;
    }
    0
}

#[inline(never)]
fn add_fold_u8_u16_fixed(a: &[u8], _b: &[u8], _ix: &[usize], _z: &mut [u16], _n: usize) -> u64 {
    let mut v = 0u16;
    for i in 0..8192 {
        let x: u16 = a[i] as u16;
        v = v.wrapping_add(x);
    }
    bits_u16(v)
}

#[inline(never)]
fn add_map_u8_u16_fixed(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u16], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u16 = a[i] as u16;
        let y: u16 = b[i] as u16;
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn add_map_u8_u64_fixed(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u64], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u64 = a[i] as u64;
        let y: u64 = b[i] as u64;
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn add_map_u8_stride2_fixed(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u8], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u8 = a[i * 2];
        let y: u8 = b[i];
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn mul_map_u8_runtime(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u8], n: usize) -> u64 {
    for i in 0..n {
        let x: u8 = a[i];
        let y: u8 = b[i];
        z[i] = x.wrapping_mul(y);
    }
    0
}

#[inline(never)]
fn div_map_f64_runtime(a: &[f64], b: &[f64], _ix: &[usize], z: &mut [f64], n: usize) -> u64 {
    for i in 0..n {
        let x: f64 = a[i];
        let y: f64 = b[i];
        z[i] = x / y;
    }
    0
}

#[inline(never)]
fn add_map_u64_stride3_fixed(a: &[u64], b: &[u64], _ix: &[usize], z: &mut [u64], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u64 = a[i * 3];
        let y: u64 = b[i];
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn sign_map_i8_i32_runtime(a: &[i8], _b: &[i8], _ix: &[usize], z: &mut [i32], n: usize) -> u64 {
    for i in 0..n {
        let x: i32 = a[i] as i32;
        z[i] = x;
    }
    0
}

#[inline(never)]
fn zero_map_u8_u32_fixed(a: &[u8], _b: &[u8], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i] as u32;
        z[i] = x;
    }
    0
}

#[inline(never)]
fn div_map_f32_batch(a: &[f32], b: &[f32], _ix: &[usize], z: &mut [f32], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: f32 = a[i];
        let y: f32 = b[i];
        z[i] = x / y;
        let i = j * 4 + 1;
        let x: f32 = a[i];
        let y: f32 = b[i];
        z[i] = x / y;
        let i = j * 4 + 2;
        let x: f32 = a[i];
        let y: f32 = b[i];
        z[i] = x / y;
        let i = j * 4 + 3;
        let x: f32 = a[i];
        let y: f32 = b[i];
        z[i] = x / y;
    }
    0
}

#[inline(never)]
fn sign_map_i16_i32_runtime(a: &[i16], _b: &[i16], _ix: &[usize], z: &mut [i32], n: usize) -> u64 {
    for i in 0..n {
        let x: i32 = a[i] as i32;
        z[i] = x;
    }
    0
}

#[inline(never)]
fn narrow_map_u16_u8_fixed(a: &[u16], _b: &[u16], _ix: &[usize], z: &mut [u8], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u16 = a[i];
        z[i] = x as u8;
    }
    0
}

#[inline(never)]
fn narrow_map_u32_u16_batch(a: &[u32], _b: &[u32], _ix: &[usize], z: &mut [u16], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: u32 = a[i];
        z[i] = x as u16;
        let i = j * 4 + 1;
        let x: u32 = a[i];
        z[i] = x as u16;
        let i = j * 4 + 2;
        let x: u32 = a[i];
        z[i] = x as u16;
        let i = j * 4 + 3;
        let x: u32 = a[i];
        z[i] = x as u16;
    }
    0
}

#[inline(never)]
fn narrow_map_u32_u16_fixed(a: &[u32], _b: &[u32], _ix: &[usize], z: &mut [u16], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i];
        z[i] = x as u16;
    }
    0
}

#[inline(never)]
fn zero_map_u8_u16_fixed(a: &[u8], _b: &[u8], _ix: &[usize], z: &mut [u16], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u16 = a[i] as u16;
        z[i] = x;
    }
    0
}

#[inline(never)]
fn zero_map_u8_u32_runtime(a: &[u8], _b: &[u8], _ix: &[usize], z: &mut [u32], n: usize) -> u64 {
    for i in 0..n {
        let x: u32 = a[i] as u32;
        z[i] = x;
    }
    0
}

#[inline(never)]
fn zero_map_u8_u64_fixed(a: &[u8], _b: &[u8], _ix: &[usize], z: &mut [u64], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u64 = a[i] as u64;
        z[i] = x;
    }
    0
}

#[inline(never)]
fn abs_map_f64_2d_runtime(a: &[f64], _b: &[f64], _ix: &[usize], z: &mut [f64], n: usize) -> u64 {
    for row in 0..n / 64 {
        for col in 0..64 {
            let i = row * 64 + col;
            let x: f64 = a[col * (n / 64) + row];
            z[i] = x.abs();
        }
    }
    0
}

#[inline(never)]
fn abs_map_i8_runtime(a: &[i8], _b: &[i8], _ix: &[usize], z: &mut [i8], n: usize) -> u64 {
    for i in 0..n {
        let x: i8 = a[i];
        z[i] = x.wrapping_abs();
    }
    0
}

#[inline(never)]
fn add_fold_f32_stride2_runtime(
    a: &[f32],
    _b: &[f32],
    _ix: &[usize],
    _z: &mut [f32],
    n: usize,
) -> u64 {
    let mut v = 0.0f32;
    for i in 0..n {
        let x: f32 = a[i * 2];
        v = v + x;
    }
    bits_f32(v)
}

#[inline(never)]
fn add_fold_f32_stride4_conditional_runtime(
    a: &[f32],
    _b: &[f32],
    _ix: &[usize],
    _z: &mut [f32],
    n: usize,
) -> u64 {
    let mut v = 0.0f32;
    for i in 0..n {
        if a[i * 4] > 63.0f32 {
            let x: f32 = a[i * 4];
            v = v + x;
        }
    }
    bits_f32(v)
}

#[inline(never)]
fn add_fold_f32_stride4_fixed(
    a: &[f32],
    _b: &[f32],
    _ix: &[usize],
    _z: &mut [f32],
    _n: usize,
) -> u64 {
    let mut v = 0.0f32;
    for i in 0..8192 {
        let x: f32 = a[i * 4];
        v = v + x;
    }
    bits_f32(v)
}

#[inline(never)]
fn add_fold_f64_conditional_runtime(
    a: &[f64],
    _b: &[f64],
    _ix: &[usize],
    _z: &mut [f64],
    n: usize,
) -> u64 {
    let mut v = 0.0f64;
    for i in 0..n {
        if a[i] > 63.0f64 {
            let x: f64 = a[i];
            v = v + x;
        }
    }
    bits_f64(v)
}

#[inline(never)]
fn add_fold_f64_reverse_runtime(
    a: &[f64],
    _b: &[f64],
    _ix: &[usize],
    _z: &mut [f64],
    n: usize,
) -> u64 {
    let mut v = 0.0f64;
    for i in 0..n {
        let x: f64 = a[n - 1 - i];
        v = v + x;
    }
    bits_f64(v)
}

#[inline(never)]
fn add_fold_f64_stride4_fixed(
    a: &[f64],
    _b: &[f64],
    _ix: &[usize],
    _z: &mut [f64],
    _n: usize,
) -> u64 {
    let mut v = 0.0f64;
    for i in 0..8192 {
        let x: f64 = a[i * 4];
        v = v + x;
    }
    bits_f64(v)
}

#[inline(never)]
fn add_fold_u16_fixed(a: &[u16], _b: &[u16], _ix: &[usize], _z: &mut [u16], _n: usize) -> u64 {
    let mut v = 0u16;
    for i in 0..8192 {
        let x: u16 = a[i];
        v = v.wrapping_add(x);
    }
    bits_u16(v)
}

#[inline(never)]
fn add_fold_u16_stride4_runtime(
    a: &[u16],
    _b: &[u16],
    _ix: &[usize],
    _z: &mut [u16],
    n: usize,
) -> u64 {
    let mut v = 0u16;
    for i in 0..n {
        let x: u16 = a[i * 4];
        v = v.wrapping_add(x);
    }
    bits_u16(v)
}

#[inline(never)]
fn add_fold_u32_2d_fixed(a: &[u32], _b: &[u32], _ix: &[usize], _z: &mut [u32], _n: usize) -> u64 {
    let mut v = 0u32;
    for row in 0..8192 / 64 {
        for col in 0..64 {
            let x: u32 = a[col * (8192 / 64) + row];
            v = v.wrapping_add(x);
        }
    }
    bits_u32(v)
}

#[inline(never)]
fn add_fold_u32_conditional_fixed(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    _z: &mut [u32],
    _n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..8192 {
        if a[i] > 63u32 {
            let x: u32 = a[i];
            v = v.wrapping_add(x);
        }
    }
    bits_u32(v)
}

#[inline(never)]
fn add_fold_u32_gather_conditional_fixed(
    a: &[u32],
    _b: &[u32],
    ix: &[usize],
    _z: &mut [u32],
    _n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..8192 {
        if a[ix[i]] > 63u32 {
            let x: u32 = a[ix[i]];
            v = v.wrapping_add(x);
        }
    }
    bits_u32(v)
}

#[inline(never)]
fn add_fold_u32_gather_fixed(
    a: &[u32],
    _b: &[u32],
    ix: &[usize],
    _z: &mut [u32],
    _n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..8192 {
        let x: u32 = a[ix[i]];
        v = v.wrapping_add(x);
    }
    bits_u32(v)
}

#[inline(never)]
fn add_fold_u32_stride2_fixed(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    _z: &mut [u32],
    _n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..8192 {
        let x: u32 = a[i * 2];
        v = v.wrapping_add(x);
    }
    bits_u32(v)
}

#[inline(never)]
fn add_fold_u32_stride2_runtime(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    _z: &mut [u32],
    n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..n {
        let x: u32 = a[i * 2];
        v = v.wrapping_add(x);
    }
    bits_u32(v)
}

#[inline(never)]
fn add_fold_u32_stride3_fixed(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    _z: &mut [u32],
    _n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..8192 {
        let x: u32 = a[i * 3];
        v = v.wrapping_add(x);
    }
    bits_u32(v)
}

#[inline(never)]
fn add_fold_u32_u64_fixed(a: &[u32], _b: &[u32], _ix: &[usize], _z: &mut [u64], _n: usize) -> u64 {
    let mut v = 0u64;
    for i in 0..8192 {
        let x: u64 = a[i] as u64;
        v = v.wrapping_add(x);
    }
    bits_u64(v)
}

#[inline(never)]
fn add_fold_u32_u8_gather_runtime(
    a: &[u32],
    _b: &[u32],
    ix: &[usize],
    _z: &mut [u8],
    n: usize,
) -> u64 {
    let mut v = 0u8;
    for i in 0..n {
        let x: u8 = a[ix[i]] as u8;
        v = v.wrapping_add(x);
    }
    bits_u8(v)
}

#[inline(never)]
fn add_fold_u64_gather_fixed(
    a: &[u64],
    _b: &[u64],
    ix: &[usize],
    _z: &mut [u64],
    _n: usize,
) -> u64 {
    let mut v = 0u64;
    for i in 0..8192 {
        let x: u64 = a[ix[i]];
        v = v.wrapping_add(x);
    }
    bits_u64(v)
}

#[inline(never)]
fn add_fold_u64_reverse_fixed(
    a: &[u64],
    _b: &[u64],
    _ix: &[usize],
    _z: &mut [u64],
    _n: usize,
) -> u64 {
    let mut v = 0u64;
    for i in 0..8192 {
        let x: u64 = a[8192 - 1 - i];
        v = v.wrapping_add(x);
    }
    bits_u64(v)
}

#[inline(never)]
fn add_fold_u64_u32_2d_fixed(
    a: &[u64],
    _b: &[u64],
    _ix: &[usize],
    _z: &mut [u32],
    _n: usize,
) -> u64 {
    let mut v = 0u32;
    for row in 0..8192 / 64 {
        for col in 0..64 {
            let x: u32 = a[col * (8192 / 64) + row] as u32;
            v = v.wrapping_add(x);
        }
    }
    bits_u32(v)
}

#[inline(never)]
fn add_fold_u64_u32_runtime(a: &[u64], _b: &[u64], _ix: &[usize], _z: &mut [u32], n: usize) -> u64 {
    let mut v = 0u32;
    for i in 0..n {
        let x: u32 = a[i] as u32;
        v = v.wrapping_add(x);
    }
    bits_u32(v)
}

#[inline(never)]
fn add_fold_u8_fixed(a: &[u8], _b: &[u8], _ix: &[usize], _z: &mut [u8], _n: usize) -> u64 {
    let mut v = 0u8;
    for i in 0..8192 {
        let x: u8 = a[i];
        v = v.wrapping_add(x);
    }
    bits_u8(v)
}

#[inline(never)]
fn add_fold_u8_runtime(a: &[u8], _b: &[u8], _ix: &[usize], _z: &mut [u8], n: usize) -> u64 {
    let mut v = 0u8;
    for i in 0..n {
        let x: u8 = a[i];
        v = v.wrapping_add(x);
    }
    bits_u8(v)
}

#[inline(never)]
fn add_fold_u8_u32_conditional_fixed(
    a: &[u8],
    _b: &[u8],
    _ix: &[usize],
    _z: &mut [u32],
    _n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..8192 {
        if a[i] > 63u8 {
            let x: u32 = a[i] as u32;
            v = v.wrapping_add(x);
        }
    }
    bits_u32(v)
}

#[inline(never)]
fn add_fold_u8_u64_fixed(a: &[u8], _b: &[u8], _ix: &[usize], _z: &mut [u64], _n: usize) -> u64 {
    let mut v = 0u64;
    for i in 0..8192 {
        let x: u64 = a[i] as u64;
        v = v.wrapping_add(x);
    }
    bits_u64(v)
}

#[inline(never)]
fn add_map_f32_2d_runtime(a: &[f32], b: &[f32], _ix: &[usize], z: &mut [f32], n: usize) -> u64 {
    for row in 0..n / 64 {
        for col in 0..64 {
            let i = row * 64 + col;
            let x: f32 = a[col * (n / 64) + row];
            let y: f32 = b[i];
            z[i] = x + y;
        }
    }
    0
}

#[inline(never)]
fn add_map_f32_conditional_fixed(
    a: &[f32],
    b: &[f32],
    _ix: &[usize],
    z: &mut [f32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        if a[i] > 63.0f32 {
            let x: f32 = a[i];
            let y: f32 = b[i];
            z[i] = x + y;
        }
    }
    0
}

#[inline(never)]
fn add_map_f32_early_batch(a: &[f32], b: &[f32], _ix: &[usize], z: &mut [f32], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        if a[i] > 126.0f32 {
            break;
        }
        let x: f32 = a[i];
        let y: f32 = b[i];
        z[i] = x + y;
        let i = j * 4 + 1;
        if a[i] > 126.0f32 {
            break;
        }
        let x: f32 = a[i];
        let y: f32 = b[i];
        z[i] = x + y;
        let i = j * 4 + 2;
        if a[i] > 126.0f32 {
            break;
        }
        let x: f32 = a[i];
        let y: f32 = b[i];
        z[i] = x + y;
        let i = j * 4 + 3;
        if a[i] > 126.0f32 {
            break;
        }
        let x: f32 = a[i];
        let y: f32 = b[i];
        z[i] = x + y;
    }
    0
}

#[inline(never)]
fn add_map_f32_early_runtime(a: &[f32], b: &[f32], _ix: &[usize], z: &mut [f32], n: usize) -> u64 {
    for i in 0..n {
        if a[i] > 126.0f32 {
            break;
        }
        let x: f32 = a[i];
        let y: f32 = b[i];
        z[i] = x + y;
    }
    0
}

#[inline(never)]
fn add_map_f32_overlap_runtime(
    a: &[f32],
    _b: &[f32],
    _ix: &[usize],
    z: &mut [f32],
    n: usize,
) -> u64 {
    for i in 0..n {
        let x: f32 = a[i];
        let y: f32 = z[i + 1];
        z[i] = x + y;
    }
    0
}

#[inline(never)]
fn add_map_f32_reverse_fixed(a: &[f32], b: &[f32], _ix: &[usize], z: &mut [f32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: f32 = a[8192 - 1 - i];
        let y: f32 = b[i];
        z[i] = x + y;
    }
    0
}

#[inline(never)]
fn add_map_f32_scatter_fixed(a: &[f32], b: &[f32], ix: &[usize], z: &mut [f32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: f32 = a[i];
        let y: f32 = b[i];
        z[ix[i]] = x + y;
    }
    0
}

#[inline(never)]
fn add_map_f64_conditional_fixed(
    a: &[f64],
    b: &[f64],
    _ix: &[usize],
    z: &mut [f64],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        if a[i] > 63.0f64 {
            let x: f64 = a[i];
            let y: f64 = b[i];
            z[i] = x + y;
        }
    }
    0
}

#[inline(never)]
fn add_map_f64_conditional_runtime(
    a: &[f64],
    b: &[f64],
    _ix: &[usize],
    z: &mut [f64],
    n: usize,
) -> u64 {
    for i in 0..n {
        if a[i] > 63.0f64 {
            let x: f64 = a[i];
            let y: f64 = b[i];
            z[i] = x + y;
        }
    }
    0
}

#[inline(never)]
fn add_map_f64_f32_batch(a: &[f64], b: &[f64], _ix: &[usize], z: &mut [f32], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: f64 = a[i];
        let y: f64 = b[i];
        z[i] = (x + y) as f32;
        let i = j * 4 + 1;
        let x: f64 = a[i];
        let y: f64 = b[i];
        z[i] = (x + y) as f32;
        let i = j * 4 + 2;
        let x: f64 = a[i];
        let y: f64 = b[i];
        z[i] = (x + y) as f32;
        let i = j * 4 + 3;
        let x: f64 = a[i];
        let y: f64 = b[i];
        z[i] = (x + y) as f32;
    }
    0
}

#[inline(never)]
fn add_map_f64_stride3_runtime(
    a: &[f64],
    b: &[f64],
    _ix: &[usize],
    z: &mut [f64],
    n: usize,
) -> u64 {
    for i in 0..n {
        let x: f64 = a[i * 3];
        let y: f64 = b[i];
        z[i] = x + y;
    }
    0
}

#[inline(never)]
fn add_map_f64_stride4_fixed(a: &[f64], b: &[f64], _ix: &[usize], z: &mut [f64], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: f64 = a[i * 4];
        let y: f64 = b[i];
        z[i] = x + y;
    }
    0
}

#[inline(never)]
fn add_map_f64_stride4_runtime(
    a: &[f64],
    b: &[f64],
    _ix: &[usize],
    z: &mut [f64],
    n: usize,
) -> u64 {
    for i in 0..n {
        let x: f64 = a[i * 4];
        let y: f64 = b[i];
        z[i] = x + y;
    }
    0
}

#[inline(never)]
fn add_map_u16_2d_conditional_fixed(
    a: &[u16],
    b: &[u16],
    _ix: &[usize],
    z: &mut [u16],
    _n: usize,
) -> u64 {
    for row in 0..8192 / 64 {
        for col in 0..64 {
            let i = row * 64 + col;
            if a[col * (8192 / 64) + row] > 63u16 {
                let x: u16 = a[col * (8192 / 64) + row];
                let y: u16 = b[i];
                z[i] = x.wrapping_add(y);
            }
        }
    }
    0
}

#[inline(never)]
fn add_map_u16_2d_fixed(a: &[u16], b: &[u16], _ix: &[usize], z: &mut [u16], _n: usize) -> u64 {
    for row in 0..8192 / 64 {
        for col in 0..64 {
            let i = row * 64 + col;
            let x: u16 = a[col * (8192 / 64) + row];
            let y: u16 = b[i];
            z[i] = x.wrapping_add(y);
        }
    }
    0
}

#[inline(never)]
fn add_map_u16_overlap_fixed(
    a: &[u16],
    _b: &[u16],
    _ix: &[usize],
    z: &mut [u16],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: u16 = a[i];
        let y: u16 = z[i + 1];
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn add_map_u16_stride2_fixed(a: &[u16], b: &[u16], _ix: &[usize], z: &mut [u16], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u16 = a[i * 2];
        let y: u16 = b[i];
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn add_map_u16_stride3_fixed(a: &[u16], b: &[u16], _ix: &[usize], z: &mut [u16], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u16 = a[i * 3];
        let y: u16 = b[i];
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn add_map_u16_stride4_fixed(a: &[u16], b: &[u16], _ix: &[usize], z: &mut [u16], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u16 = a[i * 4];
        let y: u16 = b[i];
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn add_map_u16_u32_batch(a: &[u16], b: &[u16], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: u32 = a[i] as u32;
        let y: u32 = b[i] as u32;
        z[i] = x.wrapping_add(y);
        let i = j * 4 + 1;
        let x: u32 = a[i] as u32;
        let y: u32 = b[i] as u32;
        z[i] = x.wrapping_add(y);
        let i = j * 4 + 2;
        let x: u32 = a[i] as u32;
        let y: u32 = b[i] as u32;
        z[i] = x.wrapping_add(y);
        let i = j * 4 + 3;
        let x: u32 = a[i] as u32;
        let y: u32 = b[i] as u32;
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn add_map_u16_u32_fixed(a: &[u16], b: &[u16], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i] as u32;
        let y: u32 = b[i] as u32;
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn add_map_u32_2d_runtime(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u32], n: usize) -> u64 {
    for row in 0..n / 64 {
        for col in 0..64 {
            let i = row * 64 + col;
            let x: u32 = a[col * (n / 64) + row];
            let y: u32 = b[i];
            z[i] = x.wrapping_add(y);
        }
    }
    0
}

#[inline(never)]
fn add_map_u32_early_fixed(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for i in 0..8192 {
        if a[i] > 126u32 {
            break;
        }
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn add_map_u32_gather_conditional_fixed(
    a: &[u32],
    b: &[u32],
    ix: &[usize],
    z: &mut [u32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        if a[ix[i]] > 63u32 {
            let x: u32 = a[ix[i]];
            let y: u32 = b[i];
            z[i] = x.wrapping_add(y);
        }
    }
    0
}

#[inline(never)]
fn add_map_u32_gather_conditional_runtime(
    a: &[u32],
    b: &[u32],
    ix: &[usize],
    z: &mut [u32],
    n: usize,
) -> u64 {
    for i in 0..n {
        if a[ix[i]] > 63u32 {
            let x: u32 = a[ix[i]];
            let y: u32 = b[i];
            z[i] = x.wrapping_add(y);
        }
    }
    0
}

#[inline(never)]
fn add_map_u32_gather_fixed(a: &[u32], b: &[u32], ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[ix[i]];
        let y: u32 = b[i];
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn add_map_u32_gather_runtime(a: &[u32], b: &[u32], ix: &[usize], z: &mut [u32], n: usize) -> u64 {
    for i in 0..n {
        let x: u32 = a[ix[i]];
        let y: u32 = b[i];
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn add_map_u32_stride2_conditional_fixed(
    a: &[u32],
    b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        if a[i * 2] > 63u32 {
            let x: u32 = a[i * 2];
            let y: u32 = b[i];
            z[i] = x.wrapping_add(y);
        }
    }
    0
}

#[inline(never)]
fn add_map_u32_stride4_conditional_runtime(
    a: &[u32],
    b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    n: usize,
) -> u64 {
    for i in 0..n {
        if a[i * 4] > 63u32 {
            let x: u32 = a[i * 4];
            let y: u32 = b[i];
            z[i] = x.wrapping_add(y);
        }
    }
    0
}

#[inline(never)]
fn add_map_u32_stride4_runtime(
    a: &[u32],
    b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    n: usize,
) -> u64 {
    for i in 0..n {
        let x: u32 = a[i * 4];
        let y: u32 = b[i];
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn add_map_u32_u16_batch(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u16], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = (x.wrapping_add(y)) as u16;
        let i = j * 4 + 1;
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = (x.wrapping_add(y)) as u16;
        let i = j * 4 + 2;
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = (x.wrapping_add(y)) as u16;
        let i = j * 4 + 3;
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = (x.wrapping_add(y)) as u16;
    }
    0
}

#[inline(never)]
fn add_map_u32_u16_runtime(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u16], n: usize) -> u64 {
    for i in 0..n {
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = (x.wrapping_add(y)) as u16;
    }
    0
}

#[inline(never)]
fn add_map_u32_u64_gather_fixed(
    a: &[u32],
    b: &[u32],
    ix: &[usize],
    z: &mut [u64],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: u64 = a[ix[i]] as u64;
        let y: u64 = b[i] as u64;
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn add_map_u32_u64_runtime(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u64], n: usize) -> u64 {
    for i in 0..n {
        let x: u64 = a[i] as u64;
        let y: u64 = b[i] as u64;
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn add_map_u32_u8_2d_fixed(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u8], _n: usize) -> u64 {
    for row in 0..8192 / 64 {
        for col in 0..64 {
            let i = row * 64 + col;
            let x: u32 = a[col * (8192 / 64) + row];
            let y: u32 = b[i];
            z[i] = (x.wrapping_add(y)) as u8;
        }
    }
    0
}

#[inline(never)]
fn add_map_u32_u8_stride2_fixed(
    a: &[u32],
    b: &[u32],
    _ix: &[usize],
    z: &mut [u8],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i * 2];
        let y: u32 = b[i];
        z[i] = (x.wrapping_add(y)) as u8;
    }
    0
}

#[inline(never)]
fn add_map_u64_gather_runtime(a: &[u64], b: &[u64], ix: &[usize], z: &mut [u64], n: usize) -> u64 {
    for i in 0..n {
        let x: u64 = a[ix[i]];
        let y: u64 = b[i];
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn add_map_u64_stride4_runtime(
    a: &[u64],
    b: &[u64],
    _ix: &[usize],
    z: &mut [u64],
    n: usize,
) -> u64 {
    for i in 0..n {
        let x: u64 = a[i * 4];
        let y: u64 = b[i];
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn add_map_u64_u8_runtime(a: &[u64], b: &[u64], _ix: &[usize], z: &mut [u8], n: usize) -> u64 {
    for i in 0..n {
        let x: u64 = a[i];
        let y: u64 = b[i];
        z[i] = (x.wrapping_add(y)) as u8;
    }
    0
}

#[inline(never)]
fn add_map_u8_2d_fixed(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u8], _n: usize) -> u64 {
    for row in 0..8192 / 64 {
        for col in 0..64 {
            let i = row * 64 + col;
            let x: u8 = a[col * (8192 / 64) + row];
            let y: u8 = b[i];
            z[i] = x.wrapping_add(y);
        }
    }
    0
}

#[inline(never)]
fn add_map_u8_2d_runtime(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u8], n: usize) -> u64 {
    for row in 0..n / 64 {
        for col in 0..64 {
            let i = row * 64 + col;
            let x: u8 = a[col * (n / 64) + row];
            let y: u8 = b[i];
            z[i] = x.wrapping_add(y);
        }
    }
    0
}

#[inline(never)]
fn add_map_u8_batch(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u8], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: u8 = a[i];
        let y: u8 = b[i];
        z[i] = x.wrapping_add(y);
        let i = j * 4 + 1;
        let x: u8 = a[i];
        let y: u8 = b[i];
        z[i] = x.wrapping_add(y);
        let i = j * 4 + 2;
        let x: u8 = a[i];
        let y: u8 = b[i];
        z[i] = x.wrapping_add(y);
        let i = j * 4 + 3;
        let x: u8 = a[i];
        let y: u8 = b[i];
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn add_map_u8_early_runtime(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u8], n: usize) -> u64 {
    for i in 0..n {
        if a[i] > 126u8 {
            break;
        }
        let x: u8 = a[i];
        let y: u8 = b[i];
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn add_map_u8_overlap_fixed(a: &[u8], _b: &[u8], _ix: &[usize], z: &mut [u8], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u8 = a[i];
        let y: u8 = z[i + 1];
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn add_map_u8_overlap_runtime(a: &[u8], _b: &[u8], _ix: &[usize], z: &mut [u8], n: usize) -> u64 {
    for i in 0..n {
        let x: u8 = a[i];
        let y: u8 = z[i + 1];
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn add_map_u8_stride2_runtime(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u8], n: usize) -> u64 {
    for i in 0..n {
        let x: u8 = a[i * 2];
        let y: u8 = b[i];
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn add_map_u8_stride4_runtime(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u8], n: usize) -> u64 {
    for i in 0..n {
        let x: u8 = a[i * 4];
        let y: u8 = b[i];
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn add_map_u8_u32_2d_fixed(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for row in 0..8192 / 64 {
        for col in 0..64 {
            let i = row * 64 + col;
            let x: u32 = a[col * (8192 / 64) + row] as u32;
            let y: u32 = b[i] as u32;
            z[i] = x.wrapping_add(y);
        }
    }
    0
}

#[inline(never)]
fn add_map_u8_u32_stride2_fixed(
    a: &[u8],
    b: &[u8],
    _ix: &[usize],
    z: &mut [u32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i * 2] as u32;
        let y: u32 = b[i] as u32;
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn add_map_u8_u64_runtime(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u64], n: usize) -> u64 {
    for i in 0..n {
        let x: u64 = a[i] as u64;
        let y: u64 = b[i] as u64;
        z[i] = x.wrapping_add(y);
    }
    0
}

#[inline(never)]
fn and_fold_u32_fixed(a: &[u32], _b: &[u32], _ix: &[usize], _z: &mut [u32], _n: usize) -> u64 {
    let mut v = 127u32;
    for i in 0..8192 {
        let x: u32 = a[i];
        v = v & x;
    }
    bits_u32(v)
}

#[inline(never)]
fn and_fold_u32_stride4_fixed(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    _z: &mut [u32],
    _n: usize,
) -> u64 {
    let mut v = 127u32;
    for i in 0..8192 {
        let x: u32 = a[i * 4];
        v = v & x;
    }
    bits_u32(v)
}

#[inline(never)]
fn and_fold_u64_u32_stride3_fixed(
    a: &[u64],
    _b: &[u64],
    _ix: &[usize],
    _z: &mut [u32],
    _n: usize,
) -> u64 {
    let mut v = 127u32;
    for i in 0..8192 {
        let x: u32 = a[i * 3] as u32;
        v = v & x;
    }
    bits_u32(v)
}

#[inline(never)]
fn and_map_u32_batch(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x & y;
        let i = j * 4 + 1;
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x & y;
        let i = j * 4 + 2;
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x & y;
        let i = j * 4 + 3;
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x & y;
    }
    0
}

#[inline(never)]
fn and_map_u32_early_runtime(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u32], n: usize) -> u64 {
    for i in 0..n {
        if a[i] > 126u32 {
            break;
        }
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x & y;
    }
    0
}

#[inline(never)]
fn and_map_u32_overlap_runtime(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    n: usize,
) -> u64 {
    for i in 0..n {
        let x: u32 = a[i];
        let y: u32 = z[i + 1];
        z[i] = x & y;
    }
    0
}

#[inline(never)]
fn and_map_u32_runtime(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u32], n: usize) -> u64 {
    for i in 0..n {
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x & y;
    }
    0
}

#[inline(never)]
fn and_map_u8_fixed(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u8], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u8 = a[i];
        let y: u8 = b[i];
        z[i] = x & y;
    }
    0
}

#[inline(never)]
fn and_map_u8_runtime(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u8], n: usize) -> u64 {
    for i in 0..n {
        let x: u8 = a[i];
        let y: u8 = b[i];
        z[i] = x & y;
    }
    0
}

#[inline(never)]
fn and_map_u8_u64_2d_fixed(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u64], _n: usize) -> u64 {
    for row in 0..8192 / 64 {
        for col in 0..64 {
            let i = row * 64 + col;
            let x: u64 = a[col * (8192 / 64) + row] as u64;
            let y: u64 = b[i] as u64;
            z[i] = x & y;
        }
    }
    0
}

#[inline(never)]
fn ashr_map_i16_fixed(a: &[i16], _b: &[i16], _ix: &[usize], z: &mut [i16], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: i16 = a[i];
        z[i] = x >> 3;
    }
    0
}

#[inline(never)]
fn ashr_map_i16_i8_conditional_runtime(
    a: &[i16],
    _b: &[i16],
    _ix: &[usize],
    z: &mut [i8],
    n: usize,
) -> u64 {
    for i in 0..n {
        if a[i] > 63i16 {
            let x: i16 = a[i];
            z[i] = (x >> 3) as i8;
        }
    }
    0
}

#[inline(never)]
fn ashr_map_i16_stride4_fixed(
    a: &[i16],
    _b: &[i16],
    _ix: &[usize],
    z: &mut [i16],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: i16 = a[i * 4];
        z[i] = x >> 3;
    }
    0
}

#[inline(never)]
fn ashr_map_i32_batch(a: &[i32], _b: &[i32], _ix: &[usize], z: &mut [i32], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: i32 = a[i];
        z[i] = x >> 3;
        let i = j * 4 + 1;
        let x: i32 = a[i];
        z[i] = x >> 3;
        let i = j * 4 + 2;
        let x: i32 = a[i];
        z[i] = x >> 3;
        let i = j * 4 + 3;
        let x: i32 = a[i];
        z[i] = x >> 3;
    }
    0
}

#[inline(never)]
fn ashr_map_i32_i64_fixed(a: &[i32], _b: &[i32], _ix: &[usize], z: &mut [i64], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: i64 = a[i] as i64;
        z[i] = x >> 3;
    }
    0
}

#[inline(never)]
fn ashr_map_i32_scatter_runtime(
    a: &[i32],
    _b: &[i32],
    ix: &[usize],
    z: &mut [i32],
    n: usize,
) -> u64 {
    for i in 0..n {
        let x: i32 = a[i];
        z[ix[i]] = x >> 3;
    }
    0
}

#[inline(never)]
fn avg_map_u16_conditional_fixed(
    a: &[u16],
    b: &[u16],
    _ix: &[usize],
    z: &mut [u16],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        if a[i] > 63u16 {
            let x: u16 = a[i];
            let y: u16 = b[i];
            z[i] = (x & y) + ((x ^ y) >> 1);
        }
    }
    0
}

#[inline(never)]
fn avg_map_u32_fixed(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = (x & y) + ((x ^ y) >> 1);
    }
    0
}

#[inline(never)]
fn avg_map_u32_gather_runtime(a: &[u32], b: &[u32], ix: &[usize], z: &mut [u32], n: usize) -> u64 {
    for i in 0..n {
        let x: u32 = a[ix[i]];
        let y: u32 = b[i];
        z[i] = (x & y) + ((x ^ y) >> 1);
    }
    0
}

#[inline(never)]
fn avg_map_u32_runtime(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u32], n: usize) -> u64 {
    for i in 0..n {
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = (x & y) + ((x ^ y) >> 1);
    }
    0
}

#[inline(never)]
fn avg_map_u32_u64_batch(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u64], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: u64 = a[i] as u64;
        let y: u64 = b[i] as u64;
        z[i] = (x & y) + ((x ^ y) >> 1);
        let i = j * 4 + 1;
        let x: u64 = a[i] as u64;
        let y: u64 = b[i] as u64;
        z[i] = (x & y) + ((x ^ y) >> 1);
        let i = j * 4 + 2;
        let x: u64 = a[i] as u64;
        let y: u64 = b[i] as u64;
        z[i] = (x & y) + ((x ^ y) >> 1);
        let i = j * 4 + 3;
        let x: u64 = a[i] as u64;
        let y: u64 = b[i] as u64;
        z[i] = (x & y) + ((x ^ y) >> 1);
    }
    0
}

#[inline(never)]
fn avg_map_u8_batch(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u8], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: u8 = a[i];
        let y: u8 = b[i];
        z[i] = (x & y) + ((x ^ y) >> 1);
        let i = j * 4 + 1;
        let x: u8 = a[i];
        let y: u8 = b[i];
        z[i] = (x & y) + ((x ^ y) >> 1);
        let i = j * 4 + 2;
        let x: u8 = a[i];
        let y: u8 = b[i];
        z[i] = (x & y) + ((x ^ y) >> 1);
        let i = j * 4 + 3;
        let x: u8 = a[i];
        let y: u8 = b[i];
        z[i] = (x & y) + ((x ^ y) >> 1);
    }
    0
}

#[inline(never)]
fn avg_map_u8_fixed(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u8], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u8 = a[i];
        let y: u8 = b[i];
        z[i] = (x & y) + ((x ^ y) >> 1);
    }
    0
}

#[inline(never)]
fn avg_map_u8_overlap_conditional_fixed(
    a: &[u8],
    _b: &[u8],
    _ix: &[usize],
    z: &mut [u8],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        if a[i] > 63u8 {
            let x: u8 = a[i];
            let y: u8 = z[i + 1];
            z[i] = (x & y) + ((x ^ y) >> 1);
        }
    }
    0
}

#[inline(never)]
fn avg_map_u8_runtime(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u8], n: usize) -> u64 {
    for i in 0..n {
        let x: u8 = a[i];
        let y: u8 = b[i];
        z[i] = (x & y) + ((x ^ y) >> 1);
    }
    0
}

#[inline(never)]
fn avg_map_u8_u16_fixed(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u16], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u16 = a[i] as u16;
        let y: u16 = b[i] as u16;
        z[i] = (x & y) + ((x ^ y) >> 1);
    }
    0
}

#[inline(never)]
fn avg_map_u8_u32_fixed(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i] as u32;
        let y: u32 = b[i] as u32;
        z[i] = (x & y) + ((x ^ y) >> 1);
    }
    0
}

#[inline(never)]
fn copy_map_f32_fixed(a: &[f32], _b: &[f32], _ix: &[usize], z: &mut [f32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: f32 = a[i];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn copy_map_f32_overlap_fixed(
    _a: &[f32],
    _b: &[f32],
    _ix: &[usize],
    z: &mut [f32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: f32 = z[i + 1];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn copy_map_f32_reverse_fixed(
    a: &[f32],
    _b: &[f32],
    _ix: &[usize],
    z: &mut [f32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: f32 = a[8192 - 1 - i];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn copy_map_f32_scatter_fixed(
    a: &[f32],
    _b: &[f32],
    ix: &[usize],
    z: &mut [f32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: f32 = a[i];
        z[ix[i]] = x;
    }
    0
}

#[inline(never)]
fn copy_map_f64_stride2_fixed(
    a: &[f64],
    _b: &[f64],
    _ix: &[usize],
    z: &mut [f64],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: f64 = a[i * 2];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn copy_map_f64_stride4_runtime(
    a: &[f64],
    _b: &[f64],
    _ix: &[usize],
    z: &mut [f64],
    n: usize,
) -> u64 {
    for i in 0..n {
        let x: f64 = a[i * 4];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn copy_map_u16_2d_fixed(a: &[u16], _b: &[u16], _ix: &[usize], z: &mut [u16], _n: usize) -> u64 {
    for row in 0..8192 / 64 {
        for col in 0..64 {
            let i = row * 64 + col;
            let x: u16 = a[col * (8192 / 64) + row];
            z[i] = x;
        }
    }
    0
}

#[inline(never)]
fn copy_map_u16_batch(a: &[u16], _b: &[u16], _ix: &[usize], z: &mut [u16], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: u16 = a[i];
        z[i] = x;
        let i = j * 4 + 1;
        let x: u16 = a[i];
        z[i] = x;
        let i = j * 4 + 2;
        let x: u16 = a[i];
        z[i] = x;
        let i = j * 4 + 3;
        let x: u16 = a[i];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn copy_map_u16_early_batch(a: &[u16], _b: &[u16], _ix: &[usize], z: &mut [u16], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        if a[i] > 126u16 {
            break;
        }
        let x: u16 = a[i];
        z[i] = x;
        let i = j * 4 + 1;
        if a[i] > 126u16 {
            break;
        }
        let x: u16 = a[i];
        z[i] = x;
        let i = j * 4 + 2;
        if a[i] > 126u16 {
            break;
        }
        let x: u16 = a[i];
        z[i] = x;
        let i = j * 4 + 3;
        if a[i] > 126u16 {
            break;
        }
        let x: u16 = a[i];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn copy_map_u16_gather_fixed(a: &[u16], _b: &[u16], ix: &[usize], z: &mut [u16], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u16 = a[ix[i]];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn copy_map_u16_reverse_runtime(
    a: &[u16],
    _b: &[u16],
    _ix: &[usize],
    z: &mut [u16],
    n: usize,
) -> u64 {
    for i in 0..n {
        let x: u16 = a[n - 1 - i];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn copy_map_u16_runtime(a: &[u16], _b: &[u16], _ix: &[usize], z: &mut [u16], n: usize) -> u64 {
    for i in 0..n {
        let x: u16 = a[i];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn copy_map_u16_stride2_conditional_runtime(
    a: &[u16],
    _b: &[u16],
    _ix: &[usize],
    z: &mut [u16],
    n: usize,
) -> u64 {
    for i in 0..n {
        if a[i * 2] > 63u16 {
            let x: u16 = a[i * 2];
            z[i] = x;
        }
    }
    0
}

#[inline(never)]
fn copy_map_u16_stride4_fixed(
    a: &[u16],
    _b: &[u16],
    _ix: &[usize],
    z: &mut [u16],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: u16 = a[i * 4];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn copy_map_u32_early_batch(a: &[u32], _b: &[u32], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        if a[i] > 126u32 {
            break;
        }
        let x: u32 = a[i];
        z[i] = x;
        let i = j * 4 + 1;
        if a[i] > 126u32 {
            break;
        }
        let x: u32 = a[i];
        z[i] = x;
        let i = j * 4 + 2;
        if a[i] > 126u32 {
            break;
        }
        let x: u32 = a[i];
        z[i] = x;
        let i = j * 4 + 3;
        if a[i] > 126u32 {
            break;
        }
        let x: u32 = a[i];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn copy_map_u32_early_runtime(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    n: usize,
) -> u64 {
    for i in 0..n {
        if a[i] > 126u32 {
            break;
        }
        let x: u32 = a[i];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn copy_map_u32_gather_conditional_fixed(
    a: &[u32],
    _b: &[u32],
    ix: &[usize],
    z: &mut [u32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        if a[ix[i]] > 63u32 {
            let x: u32 = a[ix[i]];
            z[i] = x;
        }
    }
    0
}

#[inline(never)]
fn copy_map_u32_stride4_conditional_fixed(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        if a[i * 4] > 63u32 {
            let x: u32 = a[i * 4];
            z[i] = x;
        }
    }
    0
}

#[inline(never)]
fn copy_map_u32_stride4_runtime(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    n: usize,
) -> u64 {
    for i in 0..n {
        let x: u32 = a[i * 4];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn copy_map_u64_2d_fixed(a: &[u64], _b: &[u64], _ix: &[usize], z: &mut [u64], _n: usize) -> u64 {
    for row in 0..8192 / 64 {
        for col in 0..64 {
            let i = row * 64 + col;
            let x: u64 = a[col * (8192 / 64) + row];
            z[i] = x;
        }
    }
    0
}

#[inline(never)]
fn copy_map_u64_batch(a: &[u64], _b: &[u64], _ix: &[usize], z: &mut [u64], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: u64 = a[i];
        z[i] = x;
        let i = j * 4 + 1;
        let x: u64 = a[i];
        z[i] = x;
        let i = j * 4 + 2;
        let x: u64 = a[i];
        z[i] = x;
        let i = j * 4 + 3;
        let x: u64 = a[i];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn copy_map_u64_early_fixed(a: &[u64], _b: &[u64], _ix: &[usize], z: &mut [u64], _n: usize) -> u64 {
    for i in 0..8192 {
        if a[i] > 126u64 {
            break;
        }
        let x: u64 = a[i];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn copy_map_u64_gather_conditional_fixed(
    a: &[u64],
    _b: &[u64],
    ix: &[usize],
    z: &mut [u64],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        if a[ix[i]] > 63u64 {
            let x: u64 = a[ix[i]];
            z[i] = x;
        }
    }
    0
}

#[inline(never)]
fn copy_map_u64_gather_conditional_runtime(
    a: &[u64],
    _b: &[u64],
    ix: &[usize],
    z: &mut [u64],
    n: usize,
) -> u64 {
    for i in 0..n {
        if a[ix[i]] > 63u64 {
            let x: u64 = a[ix[i]];
            z[i] = x;
        }
    }
    0
}

#[inline(never)]
fn copy_map_u64_stride3_fixed(
    a: &[u64],
    _b: &[u64],
    _ix: &[usize],
    z: &mut [u64],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: u64 = a[i * 3];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn copy_map_u8_2d_fixed(a: &[u8], _b: &[u8], _ix: &[usize], z: &mut [u8], _n: usize) -> u64 {
    for row in 0..8192 / 64 {
        for col in 0..64 {
            let i = row * 64 + col;
            let x: u8 = a[col * (8192 / 64) + row];
            z[i] = x;
        }
    }
    0
}

#[inline(never)]
fn copy_map_u8_conditional_fixed(
    a: &[u8],
    _b: &[u8],
    _ix: &[usize],
    z: &mut [u8],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        if a[i] > 63u8 {
            let x: u8 = a[i];
            z[i] = x;
        }
    }
    0
}

#[inline(never)]
fn copy_map_u8_gather_fixed(a: &[u8], _b: &[u8], ix: &[usize], z: &mut [u8], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u8 = a[ix[i]];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn copy_map_u8_overlap_fixed(_a: &[u8], _b: &[u8], _ix: &[usize], z: &mut [u8], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u8 = z[i + 1];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn copy_map_u8_overlap_runtime(_a: &[u8], _b: &[u8], _ix: &[usize], z: &mut [u8], n: usize) -> u64 {
    for i in 0..n {
        let x: u8 = z[i + 1];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn copy_map_u8_reverse_fixed(a: &[u8], _b: &[u8], _ix: &[usize], z: &mut [u8], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u8 = a[8192 - 1 - i];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn copy_map_u8_stride3_runtime(a: &[u8], _b: &[u8], _ix: &[usize], z: &mut [u8], n: usize) -> u64 {
    for i in 0..n {
        let x: u8 = a[i * 3];
        z[i] = x;
    }
    0
}

#[inline(never)]
fn ctpop_map_u64_u32_stride4_fixed(
    a: &[u64],
    _b: &[u64],
    _ix: &[usize],
    z: &mut [u32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: u64 = a[i * 4];
        z[i] = x.count_ones();
    }
    0
}

#[inline(never)]
fn ctpop_map_u8_fixed(a: &[u8], _b: &[u8], _ix: &[usize], z: &mut [u8], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u8 = a[i];
        z[i] = x.count_ones() as u8;
    }
    0
}

#[inline(never)]
fn div_map_f32_fixed(a: &[f32], b: &[f32], _ix: &[usize], z: &mut [f32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: f32 = a[i];
        let y: f32 = b[i];
        z[i] = x / y;
    }
    0
}

#[inline(never)]
fn div_map_f64_batch(a: &[f64], b: &[f64], _ix: &[usize], z: &mut [f64], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: f64 = a[i];
        let y: f64 = b[i];
        z[i] = x / y;
        let i = j * 4 + 1;
        let x: f64 = a[i];
        let y: f64 = b[i];
        z[i] = x / y;
        let i = j * 4 + 2;
        let x: f64 = a[i];
        let y: f64 = b[i];
        z[i] = x / y;
        let i = j * 4 + 3;
        let x: f64 = a[i];
        let y: f64 = b[i];
        z[i] = x / y;
    }
    0
}

#[inline(never)]
fn div_map_f64_fixed(a: &[f64], b: &[f64], _ix: &[usize], z: &mut [f64], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: f64 = a[i];
        let y: f64 = b[i];
        z[i] = x / y;
    }
    0
}

#[inline(never)]
fn fill_map_f32_batch(a: &[f32], _b: &[f32], _ix: &[usize], z: &mut [f32], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        z[i] = a[0];
        let i = j * 4 + 1;
        z[i] = a[0];
        let i = j * 4 + 2;
        z[i] = a[0];
        let i = j * 4 + 3;
        z[i] = a[0];
    }
    0
}

#[inline(never)]
fn fill_map_f32_fixed(a: &[f32], _b: &[f32], _ix: &[usize], z: &mut [f32], _n: usize) -> u64 {
    for i in 0..8192 {
        z[i] = a[0];
    }
    0
}

#[inline(never)]
fn fill_map_f32_reverse_fixed(
    a: &[f32],
    _b: &[f32],
    _ix: &[usize],
    z: &mut [f32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        z[8192 - 1 - i] = a[0];
    }
    0
}

#[inline(never)]
fn fill_map_f64_2d_fixed(a: &[f64], _b: &[f64], _ix: &[usize], z: &mut [f64], _n: usize) -> u64 {
    for row in 0..8192 / 64 {
        for col in 0..64 {
            z[col * (8192 / 64) + row] = a[0];
        }
    }
    0
}

#[inline(never)]
fn fill_map_f64_2d_runtime(a: &[f64], _b: &[f64], _ix: &[usize], z: &mut [f64], n: usize) -> u64 {
    for row in 0..n / 64 {
        for col in 0..64 {
            z[col * (n / 64) + row] = a[0];
        }
    }
    0
}

#[inline(never)]
fn fill_map_f64_batch(a: &[f64], _b: &[f64], _ix: &[usize], z: &mut [f64], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        z[i] = a[0];
        let i = j * 4 + 1;
        z[i] = a[0];
        let i = j * 4 + 2;
        z[i] = a[0];
        let i = j * 4 + 3;
        z[i] = a[0];
    }
    0
}

#[inline(never)]
fn fill_map_f64_fixed(a: &[f64], _b: &[f64], _ix: &[usize], z: &mut [f64], _n: usize) -> u64 {
    for i in 0..8192 {
        z[i] = a[0];
    }
    0
}

#[inline(never)]
fn fill_map_f64_stride2_runtime(
    a: &[f64],
    _b: &[f64],
    _ix: &[usize],
    z: &mut [f64],
    n: usize,
) -> u64 {
    for i in 0..n {
        z[i * 2] = a[0];
    }
    0
}

#[inline(never)]
fn fill_map_u16_2d_fixed(a: &[u16], _b: &[u16], _ix: &[usize], z: &mut [u16], _n: usize) -> u64 {
    for row in 0..8192 / 64 {
        for col in 0..64 {
            z[col * (8192 / 64) + row] = a[0];
        }
    }
    0
}

#[inline(never)]
fn fill_map_u16_batch(a: &[u16], _b: &[u16], _ix: &[usize], z: &mut [u16], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        z[i] = a[0];
        let i = j * 4 + 1;
        z[i] = a[0];
        let i = j * 4 + 2;
        z[i] = a[0];
        let i = j * 4 + 3;
        z[i] = a[0];
    }
    0
}

#[inline(never)]
fn fill_map_u16_fixed(a: &[u16], _b: &[u16], _ix: &[usize], z: &mut [u16], _n: usize) -> u64 {
    for i in 0..8192 {
        z[i] = a[0];
    }
    0
}

#[inline(never)]
fn fill_map_u16_reverse_fixed(
    a: &[u16],
    _b: &[u16],
    _ix: &[usize],
    z: &mut [u16],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        z[8192 - 1 - i] = a[0];
    }
    0
}

#[inline(never)]
fn fill_map_u16_stride4_fixed(
    a: &[u16],
    _b: &[u16],
    _ix: &[usize],
    z: &mut [u16],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        z[i * 4] = a[0];
    }
    0
}

#[inline(never)]
fn fill_map_u32_2d_fixed(a: &[u32], _b: &[u32], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for row in 0..8192 / 64 {
        for col in 0..64 {
            z[col * (8192 / 64) + row] = a[0];
        }
    }
    0
}

#[inline(never)]
fn fill_map_u32_batch(a: &[u32], _b: &[u32], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        z[i] = a[0];
        let i = j * 4 + 1;
        z[i] = a[0];
        let i = j * 4 + 2;
        z[i] = a[0];
        let i = j * 4 + 3;
        z[i] = a[0];
    }
    0
}

#[inline(never)]
fn fill_map_u32_conditional_fixed(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        if a[i] > 63u32 {
            z[i] = a[0];
        }
    }
    0
}

#[inline(never)]
fn fill_map_u32_fixed(a: &[u32], _b: &[u32], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for i in 0..8192 {
        z[i] = a[0];
    }
    0
}

#[inline(never)]
fn fill_map_u32_runtime(a: &[u32], _b: &[u32], _ix: &[usize], z: &mut [u32], n: usize) -> u64 {
    for i in 0..n {
        z[i] = a[0];
    }
    0
}

#[inline(never)]
fn fill_map_u32_scatter_fixed(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        z[i] = a[0];
    }
    0
}

#[inline(never)]
fn fill_map_u32_stride2_fixed(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        z[i * 2] = a[0];
    }
    0
}

#[inline(never)]
fn fill_map_u64_2d_conditional_fixed(
    a: &[u64],
    _b: &[u64],
    _ix: &[usize],
    z: &mut [u64],
    _n: usize,
) -> u64 {
    for row in 0..8192 / 64 {
        for col in 0..64 {
            if a[col * (8192 / 64) + row] > 63u64 {
                z[col * (8192 / 64) + row] = a[0];
            }
        }
    }
    0
}

#[inline(never)]
fn fill_map_u64_batch(a: &[u64], _b: &[u64], _ix: &[usize], z: &mut [u64], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        z[i] = a[0];
        let i = j * 4 + 1;
        z[i] = a[0];
        let i = j * 4 + 2;
        z[i] = a[0];
        let i = j * 4 + 3;
        z[i] = a[0];
    }
    0
}

#[inline(never)]
fn fill_map_u64_fixed(a: &[u64], _b: &[u64], _ix: &[usize], z: &mut [u64], _n: usize) -> u64 {
    for i in 0..8192 {
        z[i] = a[0];
    }
    0
}

#[inline(never)]
fn fill_map_u64_stride4_fixed(
    a: &[u64],
    _b: &[u64],
    _ix: &[usize],
    z: &mut [u64],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        z[i * 4] = a[0];
    }
    0
}

#[inline(never)]
fn fill_map_u8_conditional_fixed(
    a: &[u8],
    _b: &[u8],
    _ix: &[usize],
    z: &mut [u8],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        if a[i] > 63u8 {
            z[i] = a[0];
        }
    }
    0
}

#[inline(never)]
fn fill_map_u8_conditional_runtime(
    a: &[u8],
    _b: &[u8],
    _ix: &[usize],
    z: &mut [u8],
    n: usize,
) -> u64 {
    for i in 0..n {
        if a[i] > 63u8 {
            z[i] = a[0];
        }
    }
    0
}

#[inline(never)]
fn fill_map_u8_fixed(a: &[u8], _b: &[u8], _ix: &[usize], z: &mut [u8], _n: usize) -> u64 {
    for i in 0..8192 {
        z[i] = a[0];
    }
    0
}

#[inline(never)]
fn fill_map_u8_runtime(a: &[u8], _b: &[u8], _ix: &[usize], z: &mut [u8], n: usize) -> u64 {
    for i in 0..n {
        z[i] = a[0];
    }
    0
}

#[inline(never)]
fn fill_map_u8_stride2_fixed(a: &[u8], _b: &[u8], _ix: &[usize], z: &mut [u8], _n: usize) -> u64 {
    for i in 0..8192 {
        z[i * 2] = a[0];
    }
    0
}

#[inline(never)]
fn fill_map_u8_stride4_fixed(a: &[u8], _b: &[u8], _ix: &[usize], z: &mut [u8], _n: usize) -> u64 {
    for i in 0..8192 {
        z[i * 4] = a[0];
    }
    0
}

#[inline(never)]
fn find_index_f64_u64_sentinel_data(
    a: &[f64],
    _b: &[f64],
    _ix: &[usize],
    _z: &mut [u64],
    n: usize,
) -> u64 {
    for i in 0..n {
        if a[i] == 0.0f64 {
            return i as u64;
        }
    }
    n as u64
}

#[inline(never)]
fn iota_map_f32_2d_fixed(a: &[f32], _b: &[f32], _ix: &[usize], z: &mut [f32], _n: usize) -> u64 {
    for row in 0..8192 / 64 {
        for col in 0..64 {
            let i = row * 64 + col;
            z[col * (8192 / 64) + row] = a[0] + i as f32;
        }
    }
    0
}

#[inline(never)]
fn iota_map_f32_2d_runtime(a: &[f32], _b: &[f32], _ix: &[usize], z: &mut [f32], n: usize) -> u64 {
    for row in 0..n / 64 {
        for col in 0..64 {
            let i = row * 64 + col;
            z[col * (n / 64) + row] = a[0] + i as f32;
        }
    }
    0
}

#[inline(never)]
fn iota_map_f32_batch(a: &[f32], _b: &[f32], _ix: &[usize], z: &mut [f32], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        z[i] = a[0] + i as f32;
        let i = j * 4 + 1;
        z[i] = a[0] + i as f32;
        let i = j * 4 + 2;
        z[i] = a[0] + i as f32;
        let i = j * 4 + 3;
        z[i] = a[0] + i as f32;
    }
    0
}

#[inline(never)]
fn iota_map_f32_fixed(a: &[f32], _b: &[f32], _ix: &[usize], z: &mut [f32], _n: usize) -> u64 {
    for i in 0..8192 {
        z[i] = a[0] + i as f32;
    }
    0
}

#[inline(never)]
fn iota_map_f32_runtime(a: &[f32], _b: &[f32], _ix: &[usize], z: &mut [f32], n: usize) -> u64 {
    for i in 0..n {
        z[i] = a[0] + i as f32;
    }
    0
}

#[inline(never)]
fn iota_map_f32_stride2_fixed(
    a: &[f32],
    _b: &[f32],
    _ix: &[usize],
    z: &mut [f32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        z[i * 2] = a[0] + i as f32;
    }
    0
}

#[inline(never)]
fn iota_map_f64_batch(a: &[f64], _b: &[f64], _ix: &[usize], z: &mut [f64], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        z[i] = a[0] + i as f64;
        let i = j * 4 + 1;
        z[i] = a[0] + i as f64;
        let i = j * 4 + 2;
        z[i] = a[0] + i as f64;
        let i = j * 4 + 3;
        z[i] = a[0] + i as f64;
    }
    0
}

#[inline(never)]
fn iota_map_f64_fixed(a: &[f64], _b: &[f64], _ix: &[usize], z: &mut [f64], _n: usize) -> u64 {
    for i in 0..8192 {
        z[i] = a[0] + i as f64;
    }
    0
}

#[inline(never)]
fn iota_map_u16_fixed(a: &[u16], _b: &[u16], _ix: &[usize], z: &mut [u16], _n: usize) -> u64 {
    for i in 0..8192 {
        z[i] = a[0].wrapping_add(i as u16);
    }
    0
}

#[inline(never)]
fn iota_map_u16_stride2_fixed(
    a: &[u16],
    _b: &[u16],
    _ix: &[usize],
    z: &mut [u16],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        z[i * 2] = a[0].wrapping_add(i as u16);
    }
    0
}

#[inline(never)]
fn iota_map_u32_2d_runtime(a: &[u32], _b: &[u32], _ix: &[usize], z: &mut [u32], n: usize) -> u64 {
    for row in 0..n / 64 {
        for col in 0..64 {
            let i = row * 64 + col;
            z[col * (n / 64) + row] = a[0].wrapping_add(i as u32);
        }
    }
    0
}

#[inline(never)]
fn iota_map_u32_batch(a: &[u32], _b: &[u32], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        z[i] = a[0].wrapping_add(i as u32);
        let i = j * 4 + 1;
        z[i] = a[0].wrapping_add(i as u32);
        let i = j * 4 + 2;
        z[i] = a[0].wrapping_add(i as u32);
        let i = j * 4 + 3;
        z[i] = a[0].wrapping_add(i as u32);
    }
    0
}

#[inline(never)]
fn iota_map_u32_conditional_fixed(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        if a[i] > 63u32 {
            z[i] = a[0].wrapping_add(i as u32);
        }
    }
    0
}

#[inline(never)]
fn iota_map_u32_fixed(a: &[u32], _b: &[u32], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for i in 0..8192 {
        z[i] = a[0].wrapping_add(i as u32);
    }
    0
}

#[inline(never)]
fn iota_map_u32_runtime(a: &[u32], _b: &[u32], _ix: &[usize], z: &mut [u32], n: usize) -> u64 {
    for i in 0..n {
        z[i] = a[0].wrapping_add(i as u32);
    }
    0
}

#[inline(never)]
fn iota_map_u32_stride2_fixed(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        z[i * 2] = a[0].wrapping_add(i as u32);
    }
    0
}

#[inline(never)]
fn iota_map_u32_stride4_runtime(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    n: usize,
) -> u64 {
    for i in 0..n {
        z[i * 4] = a[0].wrapping_add(i as u32);
    }
    0
}

#[inline(never)]
fn iota_map_u64_fixed(a: &[u64], _b: &[u64], _ix: &[usize], z: &mut [u64], _n: usize) -> u64 {
    for i in 0..8192 {
        z[i] = a[0].wrapping_add(i as u64);
    }
    0
}

#[inline(never)]
fn iota_map_u64_reverse_fixed(
    a: &[u64],
    _b: &[u64],
    _ix: &[usize],
    z: &mut [u64],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        z[8192 - 1 - i] = a[0].wrapping_add(i as u64);
    }
    0
}

#[inline(never)]
fn iota_map_u64_runtime(a: &[u64], _b: &[u64], _ix: &[usize], z: &mut [u64], n: usize) -> u64 {
    for i in 0..n {
        z[i] = a[0].wrapping_add(i as u64);
    }
    0
}

#[inline(never)]
fn iota_map_u8_fixed(a: &[u8], _b: &[u8], _ix: &[usize], z: &mut [u8], _n: usize) -> u64 {
    for i in 0..8192 {
        z[i] = a[0].wrapping_add(i as u8);
    }
    0
}

#[inline(never)]
fn iota_map_u8_runtime(a: &[u8], _b: &[u8], _ix: &[usize], z: &mut [u8], n: usize) -> u64 {
    for i in 0..n {
        z[i] = a[0].wrapping_add(i as u8);
    }
    0
}

#[inline(never)]
fn iota_map_u8_stride2_fixed(a: &[u8], _b: &[u8], _ix: &[usize], z: &mut [u8], _n: usize) -> u64 {
    for i in 0..8192 {
        z[i * 2] = a[0].wrapping_add(i as u8);
    }
    0
}

#[inline(never)]
fn iota_map_u8_stride2_runtime(a: &[u8], _b: &[u8], _ix: &[usize], z: &mut [u8], n: usize) -> u64 {
    for i in 0..n {
        z[i * 2] = a[0].wrapping_add(i as u8);
    }
    0
}

#[inline(never)]
fn lshr_map_u16_fixed(a: &[u16], _b: &[u16], _ix: &[usize], z: &mut [u16], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u16 = a[i];
        z[i] = x >> 3;
    }
    0
}

#[inline(never)]
fn lshr_map_u32_fixed(a: &[u32], _b: &[u32], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i];
        z[i] = x >> 3;
    }
    0
}

#[inline(never)]
fn lshr_map_u32_u16_conditional_fixed(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    z: &mut [u16],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        if a[i] > 63u32 {
            let x: u32 = a[i];
            z[i] = (x >> 3) as u16;
        }
    }
    0
}

#[inline(never)]
fn lshr_map_u32_u8_stride4_runtime(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    z: &mut [u8],
    n: usize,
) -> u64 {
    for i in 0..n {
        let x: u32 = a[i * 4];
        z[i] = (x >> 3) as u8;
    }
    0
}

#[inline(never)]
fn madd_fold_f32_conditional_runtime(
    a: &[f32],
    b: &[f32],
    _ix: &[usize],
    _z: &mut [f32],
    n: usize,
) -> u64 {
    let mut v = 0.0f32;
    for i in 0..n {
        if a[i] > 63.0f32 {
            let x: f32 = a[i];
            let y: f32 = b[i];
            v = v + x * y;
        }
    }
    bits_f32(v)
}

#[inline(never)]
fn madd_fold_f32_f64_runtime(a: &[f32], b: &[f32], _ix: &[usize], _z: &mut [f64], n: usize) -> u64 {
    let mut v = 0.0f64;
    for i in 0..n {
        let x: f64 = a[i] as f64;
        let y: f64 = b[i] as f64;
        v = v + x * y;
    }
    bits_f64(v)
}

#[inline(never)]
fn madd_fold_f32_gather_fixed(
    a: &[f32],
    b: &[f32],
    ix: &[usize],
    _z: &mut [f32],
    _n: usize,
) -> u64 {
    let mut v = 0.0f32;
    for i in 0..8192 {
        let x: f32 = a[ix[i]];
        let y: f32 = b[i];
        v = v + x * y;
    }
    bits_f32(v)
}

#[inline(never)]
fn madd_fold_f32_gather_runtime(
    a: &[f32],
    b: &[f32],
    ix: &[usize],
    _z: &mut [f32],
    n: usize,
) -> u64 {
    let mut v = 0.0f32;
    for i in 0..n {
        let x: f32 = a[ix[i]];
        let y: f32 = b[i];
        v = v + x * y;
    }
    bits_f32(v)
}

#[inline(never)]
fn madd_fold_f32_stride4_fixed(
    a: &[f32],
    b: &[f32],
    _ix: &[usize],
    _z: &mut [f32],
    _n: usize,
) -> u64 {
    let mut v = 0.0f32;
    for i in 0..8192 {
        let x: f32 = a[i * 4];
        let y: f32 = b[i];
        v = v + x * y;
    }
    bits_f32(v)
}

#[inline(never)]
fn madd_fold_f64_conditional_runtime(
    a: &[f64],
    b: &[f64],
    _ix: &[usize],
    _z: &mut [f64],
    n: usize,
) -> u64 {
    let mut v = 0.0f64;
    for i in 0..n {
        if a[i] > 63.0f64 {
            let x: f64 = a[i];
            let y: f64 = b[i];
            v = v + x * y;
        }
    }
    bits_f64(v)
}

#[inline(never)]
fn madd_fold_f64_gather_runtime(
    a: &[f64],
    b: &[f64],
    ix: &[usize],
    _z: &mut [f64],
    n: usize,
) -> u64 {
    let mut v = 0.0f64;
    for i in 0..n {
        let x: f64 = a[ix[i]];
        let y: f64 = b[i];
        v = v + x * y;
    }
    bits_f64(v)
}

#[inline(never)]
fn madd_fold_f64_reverse_fixed(
    a: &[f64],
    b: &[f64],
    _ix: &[usize],
    _z: &mut [f64],
    _n: usize,
) -> u64 {
    let mut v = 0.0f64;
    for i in 0..8192 {
        let x: f64 = a[8192 - 1 - i];
        let y: f64 = b[i];
        v = v + x * y;
    }
    bits_f64(v)
}

#[inline(never)]
fn madd_fold_f64_stride2_runtime(
    a: &[f64],
    b: &[f64],
    _ix: &[usize],
    _z: &mut [f64],
    n: usize,
) -> u64 {
    let mut v = 0.0f64;
    for i in 0..n {
        let x: f64 = a[i * 2];
        let y: f64 = b[i];
        v = v + x * y;
    }
    bits_f64(v)
}

#[inline(never)]
fn madd_fold_f64_stride4_fixed(
    a: &[f64],
    b: &[f64],
    _ix: &[usize],
    _z: &mut [f64],
    _n: usize,
) -> u64 {
    let mut v = 0.0f64;
    for i in 0..8192 {
        let x: f64 = a[i * 4];
        let y: f64 = b[i];
        v = v + x * y;
    }
    bits_f64(v)
}

#[inline(never)]
fn madd_fold_u16_fixed(a: &[u16], b: &[u16], _ix: &[usize], _z: &mut [u16], _n: usize) -> u64 {
    let mut v = 0u16;
    for i in 0..8192 {
        let x: u16 = a[i];
        let y: u16 = b[i];
        v = v.wrapping_add(x.wrapping_mul(y));
    }
    bits_u16(v)
}

#[inline(never)]
fn madd_fold_u16_u32_2d_fixed(
    a: &[u16],
    b: &[u16],
    _ix: &[usize],
    _z: &mut [u32],
    _n: usize,
) -> u64 {
    let mut v = 0u32;
    for row in 0..8192 / 64 {
        for col in 0..64 {
            let i = row * 64 + col;
            let x: u32 = a[col * (8192 / 64) + row] as u32;
            let y: u32 = b[i] as u32;
            v = v.wrapping_add(x.wrapping_mul(y));
        }
    }
    bits_u32(v)
}

#[inline(never)]
fn madd_fold_u16_u32_stride2_runtime(
    a: &[u16],
    b: &[u16],
    _ix: &[usize],
    _z: &mut [u32],
    n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..n {
        let x: u32 = a[i * 2] as u32;
        let y: u32 = b[i] as u32;
        v = v.wrapping_add(x.wrapping_mul(y));
    }
    bits_u32(v)
}

#[inline(never)]
fn madd_fold_u16_u32_stride3_runtime(
    a: &[u16],
    b: &[u16],
    _ix: &[usize],
    _z: &mut [u32],
    n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..n {
        let x: u32 = a[i * 3] as u32;
        let y: u32 = b[i] as u32;
        v = v.wrapping_add(x.wrapping_mul(y));
    }
    bits_u32(v)
}

#[inline(never)]
fn madd_fold_u16_u64_conditional_fixed(
    a: &[u16],
    b: &[u16],
    _ix: &[usize],
    _z: &mut [u64],
    _n: usize,
) -> u64 {
    let mut v = 0u64;
    for i in 0..8192 {
        if a[i] > 63u16 {
            let x: u64 = a[i] as u64;
            let y: u64 = b[i] as u64;
            v = v.wrapping_add(x.wrapping_mul(y));
        }
    }
    bits_u64(v)
}

#[inline(never)]
fn madd_fold_u32_conditional_fixed(
    a: &[u32],
    b: &[u32],
    _ix: &[usize],
    _z: &mut [u32],
    _n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..8192 {
        if a[i] > 63u32 {
            let x: u32 = a[i];
            let y: u32 = b[i];
            v = v.wrapping_add(x.wrapping_mul(y));
        }
    }
    bits_u32(v)
}

#[inline(never)]
fn madd_fold_u32_conditional_runtime(
    a: &[u32],
    b: &[u32],
    _ix: &[usize],
    _z: &mut [u32],
    n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..n {
        if a[i] > 63u32 {
            let x: u32 = a[i];
            let y: u32 = b[i];
            v = v.wrapping_add(x.wrapping_mul(y));
        }
    }
    bits_u32(v)
}

#[inline(never)]
fn madd_fold_u32_gather_runtime(
    a: &[u32],
    b: &[u32],
    ix: &[usize],
    _z: &mut [u32],
    n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..n {
        let x: u32 = a[ix[i]];
        let y: u32 = b[i];
        v = v.wrapping_add(x.wrapping_mul(y));
    }
    bits_u32(v)
}

#[inline(never)]
fn madd_fold_u32_stride3_runtime(
    a: &[u32],
    b: &[u32],
    _ix: &[usize],
    _z: &mut [u32],
    n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..n {
        let x: u32 = a[i * 3];
        let y: u32 = b[i];
        v = v.wrapping_add(x.wrapping_mul(y));
    }
    bits_u32(v)
}

#[inline(never)]
fn madd_fold_u32_stride4_fixed(
    a: &[u32],
    b: &[u32],
    _ix: &[usize],
    _z: &mut [u32],
    _n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..8192 {
        let x: u32 = a[i * 4];
        let y: u32 = b[i];
        v = v.wrapping_add(x.wrapping_mul(y));
    }
    bits_u32(v)
}

#[inline(never)]
fn madd_fold_u32_u64_conditional_fixed(
    a: &[u32],
    b: &[u32],
    _ix: &[usize],
    _z: &mut [u64],
    _n: usize,
) -> u64 {
    let mut v = 0u64;
    for i in 0..8192 {
        if a[i] > 63u32 {
            let x: u64 = a[i] as u64;
            let y: u64 = b[i] as u64;
            v = v.wrapping_add(x.wrapping_mul(y));
        }
    }
    bits_u64(v)
}

#[inline(never)]
fn madd_fold_u32_u64_fixed(a: &[u32], b: &[u32], _ix: &[usize], _z: &mut [u64], _n: usize) -> u64 {
    let mut v = 0u64;
    for i in 0..8192 {
        let x: u64 = a[i] as u64;
        let y: u64 = b[i] as u64;
        v = v.wrapping_add(x.wrapping_mul(y));
    }
    bits_u64(v)
}

#[inline(never)]
fn madd_fold_u32_u64_runtime(a: &[u32], b: &[u32], _ix: &[usize], _z: &mut [u64], n: usize) -> u64 {
    let mut v = 0u64;
    for i in 0..n {
        let x: u64 = a[i] as u64;
        let y: u64 = b[i] as u64;
        v = v.wrapping_add(x.wrapping_mul(y));
    }
    bits_u64(v)
}

#[inline(never)]
fn madd_map_f32_conditional_runtime(
    a: &[f32],
    b: &[f32],
    _ix: &[usize],
    z: &mut [f32],
    n: usize,
) -> u64 {
    for i in 0..n {
        if a[i] > 63.0f32 {
            let x: f32 = a[i];
            let y: f32 = b[i];
            z[i] = z[i] + x * y;
        }
    }
    0
}

#[inline(never)]
fn madd_map_f32_early_fixed(a: &[f32], b: &[f32], _ix: &[usize], z: &mut [f32], _n: usize) -> u64 {
    for i in 0..8192 {
        if a[i] > 126.0f32 {
            break;
        }
        let x: f32 = a[i];
        let y: f32 = b[i];
        z[i] = z[i] + x * y;
    }
    0
}

#[inline(never)]
fn madd_map_f32_early_runtime(a: &[f32], b: &[f32], _ix: &[usize], z: &mut [f32], n: usize) -> u64 {
    for i in 0..n {
        if a[i] > 126.0f32 {
            break;
        }
        let x: f32 = a[i];
        let y: f32 = b[i];
        z[i] = z[i] + x * y;
    }
    0
}

#[inline(never)]
fn madd_map_f32_gather_conditional_fixed(
    a: &[f32],
    b: &[f32],
    ix: &[usize],
    z: &mut [f32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        if a[ix[i]] > 63.0f32 {
            let x: f32 = a[ix[i]];
            let y: f32 = b[i];
            z[i] = z[i] + x * y;
        }
    }
    0
}

#[inline(never)]
fn madd_map_f32_gather_fixed(a: &[f32], b: &[f32], ix: &[usize], z: &mut [f32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: f32 = a[ix[i]];
        let y: f32 = b[i];
        z[i] = z[i] + x * y;
    }
    0
}

#[inline(never)]
fn madd_map_f32_gather_runtime(a: &[f32], b: &[f32], ix: &[usize], z: &mut [f32], n: usize) -> u64 {
    for i in 0..n {
        let x: f32 = a[ix[i]];
        let y: f32 = b[i];
        z[i] = z[i] + x * y;
    }
    0
}

#[inline(never)]
fn madd_map_f32_overlap_conditional_fixed(
    a: &[f32],
    b: &[f32],
    _ix: &[usize],
    z: &mut [f32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        if a[i] > 63.0f32 {
            let x: f32 = a[i];
            let y: f32 = b[i];
            z[i] = z[i + 1] + x * y;
        }
    }
    0
}

#[inline(never)]
fn madd_map_f32_overlap_runtime(
    a: &[f32],
    b: &[f32],
    _ix: &[usize],
    z: &mut [f32],
    n: usize,
) -> u64 {
    for i in 0..n {
        let x: f32 = a[i];
        let y: f32 = b[i];
        z[i] = z[i + 1] + x * y;
    }
    0
}

#[inline(never)]
fn madd_map_f32_reverse_fixed(
    a: &[f32],
    b: &[f32],
    _ix: &[usize],
    z: &mut [f32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: f32 = a[8192 - 1 - i];
        let y: f32 = b[i];
        z[i] = z[i] + x * y;
    }
    0
}

#[inline(never)]
fn madd_map_f32_reverse_runtime(
    a: &[f32],
    b: &[f32],
    _ix: &[usize],
    z: &mut [f32],
    n: usize,
) -> u64 {
    for i in 0..n {
        let x: f32 = a[n - 1 - i];
        let y: f32 = b[i];
        z[i] = z[i] + x * y;
    }
    0
}

#[inline(never)]
fn madd_map_f32_scatter_fixed(a: &[f32], b: &[f32], ix: &[usize], z: &mut [f32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: f32 = a[i];
        let y: f32 = b[i];
        z[ix[i]] = z[i] + x * y;
    }
    0
}

#[inline(never)]
fn madd_map_f32_stride2_fixed(
    a: &[f32],
    b: &[f32],
    _ix: &[usize],
    z: &mut [f32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: f32 = a[i * 2];
        let y: f32 = b[i];
        z[i] = z[i] + x * y;
    }
    0
}

#[inline(never)]
fn madd_map_f32_stride2_runtime(
    a: &[f32],
    b: &[f32],
    _ix: &[usize],
    z: &mut [f32],
    n: usize,
) -> u64 {
    for i in 0..n {
        let x: f32 = a[i * 2];
        let y: f32 = b[i];
        z[i] = z[i] + x * y;
    }
    0
}

#[inline(never)]
fn madd_map_f32_stride4_runtime(
    a: &[f32],
    b: &[f32],
    _ix: &[usize],
    z: &mut [f32],
    n: usize,
) -> u64 {
    for i in 0..n {
        let x: f32 = a[i * 4];
        let y: f32 = b[i];
        z[i] = z[i] + x * y;
    }
    0
}

#[inline(never)]
fn madd_map_f64_conditional_fixed(
    a: &[f64],
    b: &[f64],
    _ix: &[usize],
    z: &mut [f64],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        if a[i] > 63.0f64 {
            let x: f64 = a[i];
            let y: f64 = b[i];
            z[i] = z[i] + x * y;
        }
    }
    0
}

#[inline(never)]
fn madd_map_f64_early_batch(a: &[f64], b: &[f64], _ix: &[usize], z: &mut [f64], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        if a[i] > 126.0f64 {
            break;
        }
        let x: f64 = a[i];
        let y: f64 = b[i];
        z[i] = z[i] + x * y;
        let i = j * 4 + 1;
        if a[i] > 126.0f64 {
            break;
        }
        let x: f64 = a[i];
        let y: f64 = b[i];
        z[i] = z[i] + x * y;
        let i = j * 4 + 2;
        if a[i] > 126.0f64 {
            break;
        }
        let x: f64 = a[i];
        let y: f64 = b[i];
        z[i] = z[i] + x * y;
        let i = j * 4 + 3;
        if a[i] > 126.0f64 {
            break;
        }
        let x: f64 = a[i];
        let y: f64 = b[i];
        z[i] = z[i] + x * y;
    }
    0
}

#[inline(never)]
fn madd_map_f64_overlap_fixed(
    a: &[f64],
    b: &[f64],
    _ix: &[usize],
    z: &mut [f64],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: f64 = a[i];
        let y: f64 = b[i];
        z[i] = z[i + 1] + x * y;
    }
    0
}

#[inline(never)]
fn madd_map_f64_scatter_runtime(
    a: &[f64],
    b: &[f64],
    ix: &[usize],
    z: &mut [f64],
    n: usize,
) -> u64 {
    for i in 0..n {
        let x: f64 = a[i];
        let y: f64 = b[i];
        z[ix[i]] = z[i] + x * y;
    }
    0
}

#[inline(never)]
fn madd_map_u16_batch(a: &[u16], b: &[u16], _ix: &[usize], z: &mut [u16], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: u16 = a[i];
        let y: u16 = b[i];
        z[i] = z[i].wrapping_add(x.wrapping_mul(y));
        let i = j * 4 + 1;
        let x: u16 = a[i];
        let y: u16 = b[i];
        z[i] = z[i].wrapping_add(x.wrapping_mul(y));
        let i = j * 4 + 2;
        let x: u16 = a[i];
        let y: u16 = b[i];
        z[i] = z[i].wrapping_add(x.wrapping_mul(y));
        let i = j * 4 + 3;
        let x: u16 = a[i];
        let y: u16 = b[i];
        z[i] = z[i].wrapping_add(x.wrapping_mul(y));
    }
    0
}

#[inline(never)]
fn madd_map_u16_conditional_fixed(
    a: &[u16],
    b: &[u16],
    _ix: &[usize],
    z: &mut [u16],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        if a[i] > 63u16 {
            let x: u16 = a[i];
            let y: u16 = b[i];
            z[i] = z[i].wrapping_add(x.wrapping_mul(y));
        }
    }
    0
}

#[inline(never)]
fn madd_map_u16_overlap_conditional_runtime(
    a: &[u16],
    b: &[u16],
    _ix: &[usize],
    z: &mut [u16],
    n: usize,
) -> u64 {
    for i in 0..n {
        if a[i] > 63u16 {
            let x: u16 = a[i];
            let y: u16 = b[i];
            z[i] = z[i + 1].wrapping_add(x.wrapping_mul(y));
        }
    }
    0
}

#[inline(never)]
fn madd_map_u16_runtime(a: &[u16], b: &[u16], _ix: &[usize], z: &mut [u16], n: usize) -> u64 {
    for i in 0..n {
        let x: u16 = a[i];
        let y: u16 = b[i];
        z[i] = z[i].wrapping_add(x.wrapping_mul(y));
    }
    0
}

#[inline(never)]
fn madd_map_u16_stride2_fixed(
    a: &[u16],
    b: &[u16],
    _ix: &[usize],
    z: &mut [u16],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: u16 = a[i * 2];
        let y: u16 = b[i];
        z[i] = z[i].wrapping_add(x.wrapping_mul(y));
    }
    0
}

#[inline(never)]
fn madd_map_u32_conditional_fixed(
    a: &[u32],
    b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        if a[i] > 63u32 {
            let x: u32 = a[i];
            let y: u32 = b[i];
            z[i] = z[i].wrapping_add(x.wrapping_mul(y));
        }
    }
    0
}

#[inline(never)]
fn madd_map_u32_overlap_fixed(
    a: &[u32],
    b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = z[i + 1].wrapping_add(x.wrapping_mul(y));
    }
    0
}

#[inline(never)]
fn madd_map_u32_overlap_runtime(
    a: &[u32],
    b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    n: usize,
) -> u64 {
    for i in 0..n {
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = z[i + 1].wrapping_add(x.wrapping_mul(y));
    }
    0
}

#[inline(never)]
fn madd_map_u32_stride2_fixed(
    a: &[u32],
    b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i * 2];
        let y: u32 = b[i];
        z[i] = z[i].wrapping_add(x.wrapping_mul(y));
    }
    0
}

#[inline(never)]
fn madd_map_u32_stride2_runtime(
    a: &[u32],
    b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    n: usize,
) -> u64 {
    for i in 0..n {
        let x: u32 = a[i * 2];
        let y: u32 = b[i];
        z[i] = z[i].wrapping_add(x.wrapping_mul(y));
    }
    0
}

#[inline(never)]
fn madd_map_u32_stride3_fixed(
    a: &[u32],
    b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i * 3];
        let y: u32 = b[i];
        z[i] = z[i].wrapping_add(x.wrapping_mul(y));
    }
    0
}

#[inline(never)]
fn madd_map_u32_stride4_fixed(
    a: &[u32],
    b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i * 4];
        let y: u32 = b[i];
        z[i] = z[i].wrapping_add(x.wrapping_mul(y));
    }
    0
}

#[inline(never)]
fn madd_map_u32_u64_runtime(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u64], n: usize) -> u64 {
    for i in 0..n {
        let x: u64 = a[i] as u64;
        let y: u64 = b[i] as u64;
        z[i] = z[i].wrapping_add(x.wrapping_mul(y));
    }
    0
}

#[inline(never)]
fn madd_map_u64_batch(a: &[u64], b: &[u64], _ix: &[usize], z: &mut [u64], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: u64 = a[i];
        let y: u64 = b[i];
        z[i] = z[i].wrapping_add(x.wrapping_mul(y));
        let i = j * 4 + 1;
        let x: u64 = a[i];
        let y: u64 = b[i];
        z[i] = z[i].wrapping_add(x.wrapping_mul(y));
        let i = j * 4 + 2;
        let x: u64 = a[i];
        let y: u64 = b[i];
        z[i] = z[i].wrapping_add(x.wrapping_mul(y));
        let i = j * 4 + 3;
        let x: u64 = a[i];
        let y: u64 = b[i];
        z[i] = z[i].wrapping_add(x.wrapping_mul(y));
    }
    0
}

#[inline(never)]
fn madd_map_u64_fixed(a: &[u64], b: &[u64], _ix: &[usize], z: &mut [u64], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u64 = a[i];
        let y: u64 = b[i];
        z[i] = z[i].wrapping_add(x.wrapping_mul(y));
    }
    0
}

#[inline(never)]
fn madd_map_u8_fixed(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u8], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u8 = a[i];
        let y: u8 = b[i];
        z[i] = z[i].wrapping_add(x.wrapping_mul(y));
    }
    0
}

#[inline(never)]
fn madd_map_u8_stride4_runtime(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u8], n: usize) -> u64 {
    for i in 0..n {
        let x: u8 = a[i * 4];
        let y: u8 = b[i];
        z[i] = z[i].wrapping_add(x.wrapping_mul(y));
    }
    0
}

#[inline(never)]
fn madd_map_u8_u64_fixed(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u64], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u64 = a[i] as u64;
        let y: u64 = b[i] as u64;
        z[i] = z[i].wrapping_add(x.wrapping_mul(y));
    }
    0
}

#[inline(never)]
fn madd_map_u8_u64_runtime(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u64], n: usize) -> u64 {
    for i in 0..n {
        let x: u64 = a[i] as u64;
        let y: u64 = b[i] as u64;
        z[i] = z[i].wrapping_add(x.wrapping_mul(y));
    }
    0
}

#[inline(never)]
fn max_fold_f32_f64_conditional_fixed(
    a: &[f32],
    _b: &[f32],
    _ix: &[usize],
    _z: &mut [f64],
    _n: usize,
) -> u64 {
    let mut v = 0.0f64;
    for i in 0..8192 {
        let x: f64 = a[i] as f64;
        v = if x > v { x } else { v };
    }
    bits_f64(v)
}

#[inline(never)]
fn max_fold_f64_conditional_fixed(
    a: &[f64],
    _b: &[f64],
    _ix: &[usize],
    _z: &mut [f64],
    _n: usize,
) -> u64 {
    let mut v = 0.0f64;
    for i in 0..8192 {
        let x: f64 = a[i];
        v = if x > v { x } else { v };
    }
    bits_f64(v)
}

#[inline(never)]
fn max_fold_f64_conditional_runtime(
    a: &[f64],
    _b: &[f64],
    _ix: &[usize],
    _z: &mut [f64],
    n: usize,
) -> u64 {
    let mut v = 0.0f64;
    for i in 0..n {
        let x: f64 = a[i];
        v = if x > v { x } else { v };
    }
    bits_f64(v)
}

#[inline(never)]
fn max_fold_f64_stride2_conditional_runtime(
    a: &[f64],
    _b: &[f64],
    _ix: &[usize],
    _z: &mut [f64],
    n: usize,
) -> u64 {
    let mut v = 0.0f64;
    for i in 0..n {
        let x: f64 = a[i * 2];
        v = if x > v { x } else { v };
    }
    bits_f64(v)
}

#[inline(never)]
fn max_fold_u16_conditional_fixed(
    a: &[u16],
    _b: &[u16],
    _ix: &[usize],
    _z: &mut [u16],
    _n: usize,
) -> u64 {
    let mut v = 0u16;
    for i in 0..8192 {
        let x: u16 = a[i];
        v = if x > v { x } else { v };
    }
    bits_u16(v)
}

#[inline(never)]
fn max_fold_u32_2d_conditional_fixed(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    _z: &mut [u32],
    _n: usize,
) -> u64 {
    let mut v = 0u32;
    for row in 0..8192 / 64 {
        for col in 0..64 {
            let x: u32 = a[col * (8192 / 64) + row];
            v = if x > v { x } else { v };
        }
    }
    bits_u32(v)
}

#[inline(never)]
fn max_fold_u32_stride2_conditional_runtime(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    _z: &mut [u32],
    n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..n {
        let x: u32 = a[i * 2];
        v = if x > v { x } else { v };
    }
    bits_u32(v)
}

#[inline(never)]
fn max_fold_u8_conditional_fixed(
    a: &[u8],
    _b: &[u8],
    _ix: &[usize],
    _z: &mut [u8],
    _n: usize,
) -> u64 {
    let mut v = 0u8;
    for i in 0..8192 {
        let x: u8 = a[i];
        v = if x > v { x } else { v };
    }
    bits_u8(v)
}

#[inline(never)]
fn max_map_f32_stride2_conditional_runtime(
    a: &[f32],
    b: &[f32],
    _ix: &[usize],
    z: &mut [f32],
    n: usize,
) -> u64 {
    for i in 0..n {
        let x: f32 = a[i * 2];
        let y: f32 = b[i];
        z[i] = if x > y { x } else { y };
    }
    0
}

#[inline(never)]
fn max_map_f64_conditional_fixed(
    a: &[f64],
    b: &[f64],
    _ix: &[usize],
    z: &mut [f64],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: f64 = a[i];
        let y: f64 = b[i];
        z[i] = if x > y { x } else { y };
    }
    0
}

#[inline(never)]
fn max_map_u32_conditional_fixed(
    a: &[u32],
    b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = if x > y { x } else { y };
    }
    0
}

#[inline(never)]
fn min_fold_f64_conditional_runtime(
    a: &[f64],
    _b: &[f64],
    _ix: &[usize],
    _z: &mut [f64],
    n: usize,
) -> u64 {
    let mut v = 127.0f64;
    for i in 0..n {
        let x: f64 = a[i];
        v = if x < v { x } else { v };
    }
    bits_f64(v)
}

#[inline(never)]
fn min_fold_f64_stride2_conditional_runtime(
    a: &[f64],
    _b: &[f64],
    _ix: &[usize],
    _z: &mut [f64],
    n: usize,
) -> u64 {
    let mut v = 127.0f64;
    for i in 0..n {
        let x: f64 = a[i * 2];
        v = if x < v { x } else { v };
    }
    bits_f64(v)
}

#[inline(never)]
fn min_fold_u16_u32_conditional_fixed(
    a: &[u16],
    _b: &[u16],
    _ix: &[usize],
    _z: &mut [u32],
    _n: usize,
) -> u64 {
    let mut v = 127u32;
    for i in 0..8192 {
        let x: u32 = a[i] as u32;
        v = if x < v { x } else { v };
    }
    bits_u32(v)
}

#[inline(never)]
fn min_fold_u64_u32_conditional_runtime(
    a: &[u64],
    _b: &[u64],
    _ix: &[usize],
    _z: &mut [u32],
    n: usize,
) -> u64 {
    let mut v = 127u32;
    for i in 0..n {
        let x: u32 = a[i] as u32;
        v = if x < v { x } else { v };
    }
    bits_u32(v)
}

#[inline(never)]
fn min_fold_u8_u32_conditional_runtime(
    a: &[u8],
    _b: &[u8],
    _ix: &[usize],
    _z: &mut [u32],
    n: usize,
) -> u64 {
    let mut v = 127u32;
    for i in 0..n {
        let x: u32 = a[i] as u32;
        v = if x < v { x } else { v };
    }
    bits_u32(v)
}

#[inline(never)]
fn min_map_f32_overlap_conditional_runtime(
    a: &[f32],
    _b: &[f32],
    _ix: &[usize],
    z: &mut [f32],
    n: usize,
) -> u64 {
    for i in 0..n {
        let x: f32 = a[i];
        let y: f32 = z[i + 1];
        z[i] = if x < y { x } else { y };
    }
    0
}

#[inline(never)]
fn min_map_u16_conditional_fixed(
    a: &[u16],
    b: &[u16],
    _ix: &[usize],
    z: &mut [u16],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: u16 = a[i];
        let y: u16 = b[i];
        z[i] = if x < y { x } else { y };
    }
    0
}

#[inline(never)]
fn min_map_u32_overlap_conditional_runtime(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    n: usize,
) -> u64 {
    for i in 0..n {
        let x: u32 = a[i];
        let y: u32 = z[i + 1];
        z[i] = if x < y { x } else { y };
    }
    0
}

#[inline(never)]
fn mul_fold_f32_conditional_fixed(
    a: &[f32],
    _b: &[f32],
    _ix: &[usize],
    _z: &mut [f32],
    _n: usize,
) -> u64 {
    let mut v = 1.0f32;
    for i in 0..8192 {
        if a[i] > 63.0f32 {
            let x: f32 = a[i];
            v = v * x;
        }
    }
    bits_f32(v)
}

#[inline(never)]
fn mul_fold_u32_2d_fixed(a: &[u32], _b: &[u32], _ix: &[usize], _z: &mut [u32], _n: usize) -> u64 {
    let mut v = 1u32;
    for row in 0..8192 / 64 {
        for col in 0..64 {
            let x: u32 = a[col * (8192 / 64) + row];
            v = v.wrapping_mul(x);
        }
    }
    bits_u32(v)
}

#[inline(never)]
fn mul_fold_u32_conditional_fixed(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    _z: &mut [u32],
    _n: usize,
) -> u64 {
    let mut v = 1u32;
    for i in 0..8192 {
        if a[i] > 63u32 {
            let x: u32 = a[i];
            v = v.wrapping_mul(x);
        }
    }
    bits_u32(v)
}

#[inline(never)]
fn mul_fold_u8_fixed(a: &[u8], _b: &[u8], _ix: &[usize], _z: &mut [u8], _n: usize) -> u64 {
    let mut v = 1u8;
    for i in 0..8192 {
        let x: u8 = a[i];
        v = v.wrapping_mul(x);
    }
    bits_u8(v)
}

#[inline(never)]
fn mul_map_f32_conditional_fixed(
    a: &[f32],
    b: &[f32],
    _ix: &[usize],
    z: &mut [f32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        if a[i] > 63.0f32 {
            let x: f32 = a[i];
            let y: f32 = b[i];
            z[i] = x * y;
        }
    }
    0
}

#[inline(never)]
fn mul_map_f32_early_runtime(a: &[f32], b: &[f32], _ix: &[usize], z: &mut [f32], n: usize) -> u64 {
    for i in 0..n {
        if a[i] > 126.0f32 {
            break;
        }
        let x: f32 = a[i];
        let y: f32 = b[i];
        z[i] = x * y;
    }
    0
}

#[inline(never)]
fn mul_map_f32_overlap_fixed(
    a: &[f32],
    _b: &[f32],
    _ix: &[usize],
    z: &mut [f32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: f32 = a[i];
        let y: f32 = z[i + 1];
        z[i] = x * y;
    }
    0
}

#[inline(never)]
fn mul_map_f32_reverse_runtime(
    a: &[f32],
    b: &[f32],
    _ix: &[usize],
    z: &mut [f32],
    n: usize,
) -> u64 {
    for i in 0..n {
        let x: f32 = a[n - 1 - i];
        let y: f32 = b[i];
        z[i] = x * y;
    }
    0
}

#[inline(never)]
fn mul_map_f32_stride2_fixed(a: &[f32], b: &[f32], _ix: &[usize], z: &mut [f32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: f32 = a[i * 2];
        let y: f32 = b[i];
        z[i] = x * y;
    }
    0
}

#[inline(never)]
fn mul_map_f64_2d_fixed(a: &[f64], b: &[f64], _ix: &[usize], z: &mut [f64], _n: usize) -> u64 {
    for row in 0..8192 / 64 {
        for col in 0..64 {
            let i = row * 64 + col;
            let x: f64 = a[col * (8192 / 64) + row];
            let y: f64 = b[i];
            z[i] = x * y;
        }
    }
    0
}

#[inline(never)]
fn mul_map_f64_2d_runtime(a: &[f64], b: &[f64], _ix: &[usize], z: &mut [f64], n: usize) -> u64 {
    for row in 0..n / 64 {
        for col in 0..64 {
            let i = row * 64 + col;
            let x: f64 = a[col * (n / 64) + row];
            let y: f64 = b[i];
            z[i] = x * y;
        }
    }
    0
}

#[inline(never)]
fn mul_map_f64_stride4_runtime(
    a: &[f64],
    b: &[f64],
    _ix: &[usize],
    z: &mut [f64],
    n: usize,
) -> u64 {
    for i in 0..n {
        let x: f64 = a[i * 4];
        let y: f64 = b[i];
        z[i] = x * y;
    }
    0
}

#[inline(never)]
fn mul_map_u16_fixed(a: &[u16], b: &[u16], _ix: &[usize], z: &mut [u16], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u16 = a[i];
        let y: u16 = b[i];
        z[i] = x.wrapping_mul(y);
    }
    0
}

#[inline(never)]
fn mul_map_u16_u32_batch(a: &[u16], b: &[u16], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: u32 = a[i] as u32;
        let y: u32 = b[i] as u32;
        z[i] = x.wrapping_mul(y);
        let i = j * 4 + 1;
        let x: u32 = a[i] as u32;
        let y: u32 = b[i] as u32;
        z[i] = x.wrapping_mul(y);
        let i = j * 4 + 2;
        let x: u32 = a[i] as u32;
        let y: u32 = b[i] as u32;
        z[i] = x.wrapping_mul(y);
        let i = j * 4 + 3;
        let x: u32 = a[i] as u32;
        let y: u32 = b[i] as u32;
        z[i] = x.wrapping_mul(y);
    }
    0
}

#[inline(never)]
fn mul_map_u16_u32_runtime(a: &[u16], b: &[u16], _ix: &[usize], z: &mut [u32], n: usize) -> u64 {
    for i in 0..n {
        let x: u32 = a[i] as u32;
        let y: u32 = b[i] as u32;
        z[i] = x.wrapping_mul(y);
    }
    0
}

#[inline(never)]
fn mul_map_u16_u32_stride2_runtime(
    a: &[u16],
    b: &[u16],
    _ix: &[usize],
    z: &mut [u32],
    n: usize,
) -> u64 {
    for i in 0..n {
        let x: u32 = a[i * 2] as u32;
        let y: u32 = b[i] as u32;
        z[i] = x.wrapping_mul(y);
    }
    0
}

#[inline(never)]
fn mul_map_u32_conditional_runtime(
    a: &[u32],
    b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    n: usize,
) -> u64 {
    for i in 0..n {
        if a[i] > 63u32 {
            let x: u32 = a[i];
            let y: u32 = b[i];
            z[i] = x.wrapping_mul(y);
        }
    }
    0
}

#[inline(never)]
fn mul_map_u32_early_runtime(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u32], n: usize) -> u64 {
    for i in 0..n {
        if a[i] > 126u32 {
            break;
        }
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x.wrapping_mul(y);
    }
    0
}

#[inline(never)]
fn mul_map_u32_overlap_conditional_runtime(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    n: usize,
) -> u64 {
    for i in 0..n {
        if a[i] > 63u32 {
            let x: u32 = a[i];
            let y: u32 = z[i + 1];
            z[i] = x.wrapping_mul(y);
        }
    }
    0
}

#[inline(never)]
fn mul_map_u32_overlap_runtime(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    n: usize,
) -> u64 {
    for i in 0..n {
        let x: u32 = a[i];
        let y: u32 = z[i + 1];
        z[i] = x.wrapping_mul(y);
    }
    0
}

#[inline(never)]
fn mul_map_u64_stride2_runtime(
    a: &[u64],
    b: &[u64],
    _ix: &[usize],
    z: &mut [u64],
    n: usize,
) -> u64 {
    for i in 0..n {
        let x: u64 = a[i * 2];
        let y: u64 = b[i];
        z[i] = x.wrapping_mul(y);
    }
    0
}

#[inline(never)]
fn mul_map_u8_fixed(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u8], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u8 = a[i];
        let y: u8 = b[i];
        z[i] = x.wrapping_mul(y);
    }
    0
}

#[inline(never)]
fn mul_map_u8_overlap_runtime(a: &[u8], _b: &[u8], _ix: &[usize], z: &mut [u8], n: usize) -> u64 {
    for i in 0..n {
        let x: u8 = a[i];
        let y: u8 = z[i + 1];
        z[i] = x.wrapping_mul(y);
    }
    0
}

#[inline(never)]
fn mul_map_u8_u16_fixed(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u16], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u16 = a[i] as u16;
        let y: u16 = b[i] as u16;
        z[i] = x.wrapping_mul(y);
    }
    0
}

#[inline(never)]
fn mul_map_u8_u16_runtime(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u16], n: usize) -> u64 {
    for i in 0..n {
        let x: u16 = a[i] as u16;
        let y: u16 = b[i] as u16;
        z[i] = x.wrapping_mul(y);
    }
    0
}

#[inline(never)]
fn mul_map_u8_u16_stride2_runtime(
    a: &[u8],
    b: &[u8],
    _ix: &[usize],
    z: &mut [u16],
    n: usize,
) -> u64 {
    for i in 0..n {
        let x: u16 = a[i * 2] as u16;
        let y: u16 = b[i] as u16;
        z[i] = x.wrapping_mul(y);
    }
    0
}

#[inline(never)]
fn mul_map_u8_u32_fixed(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i] as u32;
        let y: u32 = b[i] as u32;
        z[i] = x.wrapping_mul(y);
    }
    0
}

#[inline(never)]
fn mul_map_u8_u32_runtime(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u32], n: usize) -> u64 {
    for i in 0..n {
        let x: u32 = a[i] as u32;
        let y: u32 = b[i] as u32;
        z[i] = x.wrapping_mul(y);
    }
    0
}

#[inline(never)]
fn mul_map_u8_u32_stride2_fixed(
    a: &[u8],
    b: &[u8],
    _ix: &[usize],
    z: &mut [u32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i * 2] as u32;
        let y: u32 = b[i] as u32;
        z[i] = x.wrapping_mul(y);
    }
    0
}

#[inline(never)]
fn narrow_map_u16_u8_batch(a: &[u16], _b: &[u16], _ix: &[usize], z: &mut [u8], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: u16 = a[i];
        z[i] = x as u8;
        let i = j * 4 + 1;
        let x: u16 = a[i];
        z[i] = x as u8;
        let i = j * 4 + 2;
        let x: u16 = a[i];
        z[i] = x as u8;
        let i = j * 4 + 3;
        let x: u16 = a[i];
        z[i] = x as u8;
    }
    0
}

#[inline(never)]
fn narrow_map_u16_u8_conditional_runtime(
    a: &[u16],
    _b: &[u16],
    _ix: &[usize],
    z: &mut [u8],
    n: usize,
) -> u64 {
    for i in 0..n {
        if a[i] > 63u16 {
            let x: u16 = a[i];
            z[i] = x as u8;
        }
    }
    0
}

#[inline(never)]
fn narrow_map_u32_u16_2d_fixed(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    z: &mut [u16],
    _n: usize,
) -> u64 {
    for row in 0..8192 / 64 {
        for col in 0..64 {
            let i = row * 64 + col;
            let x: u32 = a[col * (8192 / 64) + row];
            z[i] = x as u16;
        }
    }
    0
}

#[inline(never)]
fn narrow_map_u32_u16_2d_runtime(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    z: &mut [u16],
    n: usize,
) -> u64 {
    for row in 0..n / 64 {
        for col in 0..64 {
            let i = row * 64 + col;
            let x: u32 = a[col * (n / 64) + row];
            z[i] = x as u16;
        }
    }
    0
}

#[inline(never)]
fn narrow_map_u32_u16_conditional_runtime(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    z: &mut [u16],
    n: usize,
) -> u64 {
    for i in 0..n {
        if a[i] > 63u32 {
            let x: u32 = a[i];
            z[i] = x as u16;
        }
    }
    0
}

#[inline(never)]
fn narrow_map_u32_u16_early_runtime(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    z: &mut [u16],
    n: usize,
) -> u64 {
    for i in 0..n {
        if a[i] > 126u32 {
            break;
        }
        let x: u32 = a[i];
        z[i] = x as u16;
    }
    0
}

#[inline(never)]
fn narrow_map_u32_u16_runtime(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    z: &mut [u16],
    n: usize,
) -> u64 {
    for i in 0..n {
        let x: u32 = a[i];
        z[i] = x as u16;
    }
    0
}

#[inline(never)]
fn narrow_map_u32_u16_stride2_fixed(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    z: &mut [u16],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i * 2];
        z[i] = x as u16;
    }
    0
}

#[inline(never)]
fn narrow_map_u32_u8_2d_runtime(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    z: &mut [u8],
    n: usize,
) -> u64 {
    for row in 0..n / 64 {
        for col in 0..64 {
            let i = row * 64 + col;
            let x: u32 = a[col * (n / 64) + row];
            z[i] = x as u8;
        }
    }
    0
}

#[inline(never)]
fn narrow_map_u32_u8_batch(a: &[u32], _b: &[u32], _ix: &[usize], z: &mut [u8], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: u32 = a[i];
        z[i] = x as u8;
        let i = j * 4 + 1;
        let x: u32 = a[i];
        z[i] = x as u8;
        let i = j * 4 + 2;
        let x: u32 = a[i];
        z[i] = x as u8;
        let i = j * 4 + 3;
        let x: u32 = a[i];
        z[i] = x as u8;
    }
    0
}

#[inline(never)]
fn narrow_map_u32_u8_fixed(a: &[u32], _b: &[u32], _ix: &[usize], z: &mut [u8], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i];
        z[i] = x as u8;
    }
    0
}

#[inline(never)]
fn narrow_map_u32_u8_runtime(a: &[u32], _b: &[u32], _ix: &[usize], z: &mut [u8], n: usize) -> u64 {
    for i in 0..n {
        let x: u32 = a[i];
        z[i] = x as u8;
    }
    0
}

#[inline(never)]
fn narrow_map_u32_u8_stride4_fixed(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    z: &mut [u8],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i * 4];
        z[i] = x as u8;
    }
    0
}

#[inline(never)]
fn narrow_map_u64_u32_scatter_runtime(
    a: &[u64],
    _b: &[u64],
    ix: &[usize],
    z: &mut [u32],
    n: usize,
) -> u64 {
    for i in 0..n {
        let x: u64 = a[i];
        z[ix[i]] = x as u32;
    }
    0
}

#[inline(never)]
fn narrow_map_u64_u8_runtime(a: &[u64], _b: &[u64], _ix: &[usize], z: &mut [u8], n: usize) -> u64 {
    for i in 0..n {
        let x: u64 = a[i];
        z[i] = x as u8;
    }
    0
}

#[inline(never)]
fn or_fold_u16_u32_fixed(a: &[u16], _b: &[u16], _ix: &[usize], _z: &mut [u32], _n: usize) -> u64 {
    let mut v = 0u32;
    for i in 0..8192 {
        let x: u32 = a[i] as u32;
        v = v | x;
    }
    bits_u32(v)
}

#[inline(never)]
fn or_fold_u32_2d_fixed(a: &[u32], _b: &[u32], _ix: &[usize], _z: &mut [u32], _n: usize) -> u64 {
    let mut v = 0u32;
    for row in 0..8192 / 64 {
        for col in 0..64 {
            let x: u32 = a[col * (8192 / 64) + row];
            v = v | x;
        }
    }
    bits_u32(v)
}

#[inline(never)]
fn or_fold_u32_fixed(a: &[u32], _b: &[u32], _ix: &[usize], _z: &mut [u32], _n: usize) -> u64 {
    let mut v = 0u32;
    for i in 0..8192 {
        let x: u32 = a[i];
        v = v | x;
    }
    bits_u32(v)
}

#[inline(never)]
fn or_fold_u32_reverse_fixed(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    _z: &mut [u32],
    _n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..8192 {
        let x: u32 = a[8192 - 1 - i];
        v = v | x;
    }
    bits_u32(v)
}

#[inline(never)]
fn or_fold_u8_fixed(a: &[u8], _b: &[u8], _ix: &[usize], _z: &mut [u8], _n: usize) -> u64 {
    let mut v = 0u8;
    for i in 0..8192 {
        let x: u8 = a[i];
        v = v | x;
    }
    bits_u8(v)
}

#[inline(never)]
fn or_fold_u8_u32_runtime(a: &[u8], _b: &[u8], _ix: &[usize], _z: &mut [u32], n: usize) -> u64 {
    let mut v = 0u32;
    for i in 0..n {
        let x: u32 = a[i] as u32;
        v = v | x;
    }
    bits_u32(v)
}

#[inline(never)]
fn or_map_u32_batch(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x | y;
        let i = j * 4 + 1;
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x | y;
        let i = j * 4 + 2;
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x | y;
        let i = j * 4 + 3;
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x | y;
    }
    0
}

#[inline(never)]
fn or_map_u32_conditional_runtime(
    a: &[u32],
    b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    n: usize,
) -> u64 {
    for i in 0..n {
        if a[i] > 63u32 {
            let x: u32 = a[i];
            let y: u32 = b[i];
            z[i] = x | y;
        }
    }
    0
}

#[inline(never)]
fn or_map_u32_early_runtime(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u32], n: usize) -> u64 {
    for i in 0..n {
        if a[i] > 126u32 {
            break;
        }
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x | y;
    }
    0
}

#[inline(never)]
fn or_map_u32_fixed(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x | y;
    }
    0
}

#[inline(never)]
fn or_map_u32_runtime(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u32], n: usize) -> u64 {
    for i in 0..n {
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x | y;
    }
    0
}

#[inline(never)]
fn or_map_u64_fixed(a: &[u64], b: &[u64], _ix: &[usize], z: &mut [u64], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u64 = a[i];
        let y: u64 = b[i];
        z[i] = x | y;
    }
    0
}

#[inline(never)]
fn or_map_u64_runtime(a: &[u64], b: &[u64], _ix: &[usize], z: &mut [u64], n: usize) -> u64 {
    for i in 0..n {
        let x: u64 = a[i];
        let y: u64 = b[i];
        z[i] = x | y;
    }
    0
}

#[inline(never)]
fn or_map_u8_2d_fixed(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u8], _n: usize) -> u64 {
    for row in 0..8192 / 64 {
        for col in 0..64 {
            let i = row * 64 + col;
            let x: u8 = a[col * (8192 / 64) + row];
            let y: u8 = b[i];
            z[i] = x | y;
        }
    }
    0
}

#[inline(never)]
fn or_map_u8_batch(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u8], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: u8 = a[i];
        let y: u8 = b[i];
        z[i] = x | y;
        let i = j * 4 + 1;
        let x: u8 = a[i];
        let y: u8 = b[i];
        z[i] = x | y;
        let i = j * 4 + 2;
        let x: u8 = a[i];
        let y: u8 = b[i];
        z[i] = x | y;
        let i = j * 4 + 3;
        let x: u8 = a[i];
        let y: u8 = b[i];
        z[i] = x | y;
    }
    0
}

#[inline(never)]
fn or_map_u8_fixed(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u8], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u8 = a[i];
        let y: u8 = b[i];
        z[i] = x | y;
    }
    0
}

#[inline(never)]
fn or_map_u8_u16_fixed(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u16], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u16 = a[i] as u16;
        let y: u16 = b[i] as u16;
        z[i] = x | y;
    }
    0
}

#[inline(never)]
fn or_map_u8_u32_fixed(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i] as u32;
        let y: u32 = b[i] as u32;
        z[i] = x | y;
    }
    0
}

#[inline(never)]
fn select_fold_f64_conditional_fixed(
    a: &[f64],
    _b: &[f64],
    _ix: &[usize],
    _z: &mut [f64],
    _n: usize,
) -> u64 {
    let mut v = 0.0f64;
    for i in 0..8192 {
        let x: f64 = a[i];
        v = if x > 63.0f64 { x } else { v };
    }
    bits_f64(v)
}

#[inline(never)]
fn select_fold_f64_conditional_runtime(
    a: &[f64],
    _b: &[f64],
    _ix: &[usize],
    _z: &mut [f64],
    n: usize,
) -> u64 {
    let mut v = 0.0f64;
    for i in 0..n {
        let x: f64 = a[i];
        v = if x > 63.0f64 { x } else { v };
    }
    bits_f64(v)
}

#[inline(never)]
fn select_fold_u32_2d_conditional_fixed(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    _z: &mut [u32],
    _n: usize,
) -> u64 {
    let mut v = 0u32;
    for row in 0..8192 / 64 {
        for col in 0..64 {
            let x: u32 = a[col * (8192 / 64) + row];
            v = if x > 63u32 { x } else { v };
        }
    }
    bits_u32(v)
}

#[inline(never)]
fn select_fold_u32_reverse_conditional_fixed(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    _z: &mut [u32],
    _n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..8192 {
        let x: u32 = a[8192 - 1 - i];
        v = if x > 63u32 { x } else { v };
    }
    bits_u32(v)
}

#[inline(never)]
fn select_fold_u32_u64_conditional_fixed(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    _z: &mut [u64],
    _n: usize,
) -> u64 {
    let mut v = 0u64;
    for i in 0..8192 {
        let x: u64 = a[i] as u64;
        v = if x > 63u64 { x } else { v };
    }
    bits_u64(v)
}

#[inline(never)]
fn select_fold_u32_u8_conditional_runtime(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    _z: &mut [u8],
    n: usize,
) -> u64 {
    let mut v = 0u8;
    for i in 0..n {
        let x: u8 = a[i] as u8;
        v = if x > 63u8 { x } else { v };
    }
    bits_u8(v)
}

#[inline(never)]
fn select_fold_u8_conditional_fixed(
    a: &[u8],
    _b: &[u8],
    _ix: &[usize],
    _z: &mut [u8],
    _n: usize,
) -> u64 {
    let mut v = 0u8;
    for i in 0..8192 {
        let x: u8 = a[i];
        v = if x > 63u8 { x } else { v };
    }
    bits_u8(v)
}

#[inline(never)]
fn select_fold_u8_conditional_runtime(
    a: &[u8],
    _b: &[u8],
    _ix: &[usize],
    _z: &mut [u8],
    n: usize,
) -> u64 {
    let mut v = 0u8;
    for i in 0..n {
        let x: u8 = a[i];
        v = if x > 63u8 { x } else { v };
    }
    bits_u8(v)
}

#[inline(never)]
fn select_fold_u8_u32_conditional_fixed(
    a: &[u8],
    _b: &[u8],
    _ix: &[usize],
    _z: &mut [u32],
    _n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..8192 {
        let x: u32 = a[i] as u32;
        v = if x > 63u32 { x } else { v };
    }
    bits_u32(v)
}

#[inline(never)]
fn select_map_f32_conditional_fixed(
    a: &[f32],
    b: &[f32],
    _ix: &[usize],
    z: &mut [f32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: f32 = a[i];
        let y: f32 = b[i];
        z[i] = if x > 63.0f32 { x } else { y };
    }
    0
}

#[inline(never)]
fn select_map_f64_conditional_batch(
    a: &[f64],
    b: &[f64],
    _ix: &[usize],
    z: &mut [f64],
    _n: usize,
) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: f64 = a[i];
        let y: f64 = b[i];
        z[i] = if x > 63.0f64 { x } else { y };
        let i = j * 4 + 1;
        let x: f64 = a[i];
        let y: f64 = b[i];
        z[i] = if x > 63.0f64 { x } else { y };
        let i = j * 4 + 2;
        let x: f64 = a[i];
        let y: f64 = b[i];
        z[i] = if x > 63.0f64 { x } else { y };
        let i = j * 4 + 3;
        let x: f64 = a[i];
        let y: f64 = b[i];
        z[i] = if x > 63.0f64 { x } else { y };
    }
    0
}

#[inline(never)]
fn select_map_f64_conditional_fixed(
    a: &[f64],
    b: &[f64],
    _ix: &[usize],
    z: &mut [f64],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: f64 = a[i];
        let y: f64 = b[i];
        z[i] = if x > 63.0f64 { x } else { y };
    }
    0
}

#[inline(never)]
fn select_map_f64_conditional_runtime(
    a: &[f64],
    b: &[f64],
    _ix: &[usize],
    z: &mut [f64],
    n: usize,
) -> u64 {
    for i in 0..n {
        let x: f64 = a[i];
        let y: f64 = b[i];
        z[i] = if x > 63.0f64 { x } else { y };
    }
    0
}

#[inline(never)]
fn select_map_f64_stride2_conditional_fixed(
    a: &[f64],
    b: &[f64],
    _ix: &[usize],
    z: &mut [f64],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: f64 = a[i * 2];
        let y: f64 = b[i];
        z[i] = if x > 63.0f64 { x } else { y };
    }
    0
}

#[inline(never)]
fn select_map_u16_2d_conditional_fixed(
    a: &[u16],
    b: &[u16],
    _ix: &[usize],
    z: &mut [u16],
    _n: usize,
) -> u64 {
    for row in 0..8192 / 64 {
        for col in 0..64 {
            let i = row * 64 + col;
            let x: u16 = a[col * (8192 / 64) + row];
            let y: u16 = b[i];
            z[i] = if x > 63u16 { x } else { y };
        }
    }
    0
}

#[inline(never)]
fn select_map_u16_u32_conditional_fixed(
    a: &[u16],
    b: &[u16],
    _ix: &[usize],
    z: &mut [u32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i] as u32;
        let y: u32 = b[i] as u32;
        z[i] = if x > 63u32 { x } else { y };
    }
    0
}

#[inline(never)]
fn select_map_u16_u8_conditional_runtime(
    a: &[u16],
    b: &[u16],
    _ix: &[usize],
    z: &mut [u8],
    n: usize,
) -> u64 {
    for i in 0..n {
        let x: u16 = a[i];
        let y: u16 = b[i];
        z[i] = (if x > 63u16 { x } else { y }) as u8;
    }
    0
}

#[inline(never)]
fn select_map_u32_stride4_conditional_fixed(
    a: &[u32],
    b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i * 4];
        let y: u32 = b[i];
        z[i] = if x > 63u32 { x } else { y };
    }
    0
}

#[inline(never)]
fn select_map_u32_u16_conditional_fixed(
    a: &[u32],
    b: &[u32],
    _ix: &[usize],
    z: &mut [u16],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = (if x > 63u32 { x } else { y }) as u16;
    }
    0
}

#[inline(never)]
fn select_map_u32_u16_conditional_runtime(
    a: &[u32],
    b: &[u32],
    _ix: &[usize],
    z: &mut [u16],
    n: usize,
) -> u64 {
    for i in 0..n {
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = (if x > 63u32 { x } else { y }) as u16;
    }
    0
}

#[inline(never)]
fn select_map_u32_u8_conditional_fixed(
    a: &[u32],
    b: &[u32],
    _ix: &[usize],
    z: &mut [u8],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = (if x > 63u32 { x } else { y }) as u8;
    }
    0
}

#[inline(never)]
fn select_map_u64_2d_conditional_fixed(
    a: &[u64],
    b: &[u64],
    _ix: &[usize],
    z: &mut [u64],
    _n: usize,
) -> u64 {
    for row in 0..8192 / 64 {
        for col in 0..64 {
            let i = row * 64 + col;
            let x: u64 = a[col * (8192 / 64) + row];
            let y: u64 = b[i];
            z[i] = if x > 63u64 { x } else { y };
        }
    }
    0
}

#[inline(never)]
fn select_map_u64_u8_conditional_runtime(
    a: &[u64],
    b: &[u64],
    _ix: &[usize],
    z: &mut [u8],
    n: usize,
) -> u64 {
    for i in 0..n {
        let x: u64 = a[i];
        let y: u64 = b[i];
        z[i] = (if x > 63u64 { x } else { y }) as u8;
    }
    0
}

#[inline(never)]
fn select_map_u8_conditional_runtime(
    a: &[u8],
    b: &[u8],
    _ix: &[usize],
    z: &mut [u8],
    n: usize,
) -> u64 {
    for i in 0..n {
        let x: u8 = a[i];
        let y: u8 = b[i];
        z[i] = if x > 63u8 { x } else { y };
    }
    0
}

#[inline(never)]
fn shl_map_u16_fixed(a: &[u16], _b: &[u16], _ix: &[usize], z: &mut [u16], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u16 = a[i];
        z[i] = x.wrapping_shl(3);
    }
    0
}

#[inline(never)]
fn shl_map_u16_stride4_fixed(
    a: &[u16],
    _b: &[u16],
    _ix: &[usize],
    z: &mut [u16],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: u16 = a[i * 4];
        z[i] = x.wrapping_shl(3);
    }
    0
}

#[inline(never)]
fn shl_map_u16_u32_fixed(a: &[u16], _b: &[u16], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i] as u32;
        z[i] = x.wrapping_shl(3);
    }
    0
}

#[inline(never)]
fn shl_map_u16_u8_runtime(a: &[u16], _b: &[u16], _ix: &[usize], z: &mut [u8], n: usize) -> u64 {
    for i in 0..n {
        let x: u16 = a[i];
        z[i] = (x.wrapping_shl(3)) as u8;
    }
    0
}

#[inline(never)]
fn shl_map_u32_2d_fixed(a: &[u32], _b: &[u32], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for row in 0..8192 / 64 {
        for col in 0..64 {
            let i = row * 64 + col;
            let x: u32 = a[col * (8192 / 64) + row];
            z[i] = x.wrapping_shl(3);
        }
    }
    0
}

#[inline(never)]
fn shl_map_u32_stride2_fixed(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i * 2];
        z[i] = x.wrapping_shl(3);
    }
    0
}

#[inline(never)]
fn shl_map_u32_stride4_fixed(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i * 4];
        z[i] = x.wrapping_shl(3);
    }
    0
}

#[inline(never)]
fn shl_map_u32_u64_fixed(a: &[u32], _b: &[u32], _ix: &[usize], z: &mut [u64], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u64 = a[i] as u64;
        z[i] = x.wrapping_shl(3);
    }
    0
}

#[inline(never)]
fn shl_map_u64_fixed(a: &[u64], _b: &[u64], _ix: &[usize], z: &mut [u64], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u64 = a[i];
        z[i] = x.wrapping_shl(3);
    }
    0
}

#[inline(never)]
fn shl_map_u8_fixed(a: &[u8], _b: &[u8], _ix: &[usize], z: &mut [u8], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u8 = a[i];
        z[i] = x.wrapping_shl(3);
    }
    0
}

#[inline(never)]
fn shl_map_u8_u32_fixed(a: &[u8], _b: &[u8], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i] as u32;
        z[i] = x.wrapping_shl(3);
    }
    0
}

#[inline(never)]
fn sign_map_i16_i32_fixed(a: &[i16], _b: &[i16], _ix: &[usize], z: &mut [i32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: i32 = a[i] as i32;
        z[i] = x;
    }
    0
}

#[inline(never)]
fn sign_map_i8_i16_fixed(a: &[i8], _b: &[i8], _ix: &[usize], z: &mut [i16], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: i16 = a[i] as i16;
        z[i] = x;
    }
    0
}

#[inline(never)]
fn sign_map_i8_i16_runtime(a: &[i8], _b: &[i8], _ix: &[usize], z: &mut [i16], n: usize) -> u64 {
    for i in 0..n {
        let x: i16 = a[i] as i16;
        z[i] = x;
    }
    0
}

#[inline(never)]
fn sign_map_i8_i16_stride3_conditional_fixed(
    a: &[i8],
    _b: &[i8],
    _ix: &[usize],
    z: &mut [i16],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        if a[i * 3] > 63i8 {
            let x: i16 = a[i * 3] as i16;
            z[i] = x;
        }
    }
    0
}

#[inline(never)]
fn sign_map_i8_i32_stride2_fixed(
    a: &[i8],
    _b: &[i8],
    _ix: &[usize],
    z: &mut [i32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: i32 = a[i * 2] as i32;
        z[i] = x;
    }
    0
}

#[inline(never)]
fn sign_map_i8_i32_stride2_runtime(
    a: &[i8],
    _b: &[i8],
    _ix: &[usize],
    z: &mut [i32],
    n: usize,
) -> u64 {
    for i in 0..n {
        let x: i32 = a[i * 2] as i32;
        z[i] = x;
    }
    0
}

#[inline(never)]
fn sign_map_i8_i64_runtime(a: &[i8], _b: &[i8], _ix: &[usize], z: &mut [i64], n: usize) -> u64 {
    for i in 0..n {
        let x: i64 = a[i] as i64;
        z[i] = x;
    }
    0
}

#[inline(never)]
fn sub_fold_f32_fixed(a: &[f32], _b: &[f32], _ix: &[usize], _z: &mut [f32], _n: usize) -> u64 {
    let mut v = 0.0f32;
    for i in 0..8192 {
        let x: f32 = a[i];
        v = v - x;
    }
    bits_f32(v)
}

#[inline(never)]
fn sub_fold_f64_fixed(a: &[f64], _b: &[f64], _ix: &[usize], _z: &mut [f64], _n: usize) -> u64 {
    let mut v = 0.0f64;
    for i in 0..8192 {
        let x: f64 = a[i];
        v = v - x;
    }
    bits_f64(v)
}

#[inline(never)]
fn sub_fold_u16_fixed(a: &[u16], _b: &[u16], _ix: &[usize], _z: &mut [u16], _n: usize) -> u64 {
    let mut v = 0u16;
    for i in 0..8192 {
        let x: u16 = a[i];
        v = v.wrapping_sub(x);
    }
    bits_u16(v)
}

#[inline(never)]
fn sub_fold_u16_u32_2d_fixed(
    a: &[u16],
    _b: &[u16],
    _ix: &[usize],
    _z: &mut [u32],
    _n: usize,
) -> u64 {
    let mut v = 0u32;
    for row in 0..8192 / 64 {
        for col in 0..64 {
            let x: u32 = a[col * (8192 / 64) + row] as u32;
            v = v.wrapping_sub(x);
        }
    }
    bits_u32(v)
}

#[inline(never)]
fn sub_fold_u16_u32_stride4_fixed(
    a: &[u16],
    _b: &[u16],
    _ix: &[usize],
    _z: &mut [u32],
    _n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..8192 {
        let x: u32 = a[i * 4] as u32;
        v = v.wrapping_sub(x);
    }
    bits_u32(v)
}

#[inline(never)]
fn sub_fold_u32_2d_fixed(a: &[u32], _b: &[u32], _ix: &[usize], _z: &mut [u32], _n: usize) -> u64 {
    let mut v = 0u32;
    for row in 0..8192 / 64 {
        for col in 0..64 {
            let x: u32 = a[col * (8192 / 64) + row];
            v = v.wrapping_sub(x);
        }
    }
    bits_u32(v)
}

#[inline(never)]
fn sub_fold_u32_conditional_runtime(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    _z: &mut [u32],
    n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..n {
        if a[i] > 63u32 {
            let x: u32 = a[i];
            v = v.wrapping_sub(x);
        }
    }
    bits_u32(v)
}

#[inline(never)]
fn sub_fold_u32_early_runtime(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    _z: &mut [u32],
    n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..n {
        if a[i] > 126u32 {
            break;
        }
        let x: u32 = a[i];
        v = v.wrapping_sub(x);
    }
    bits_u32(v)
}

#[inline(never)]
fn sub_fold_u32_fixed(a: &[u32], _b: &[u32], _ix: &[usize], _z: &mut [u32], _n: usize) -> u64 {
    let mut v = 0u32;
    for i in 0..8192 {
        let x: u32 = a[i];
        v = v.wrapping_sub(x);
    }
    bits_u32(v)
}

#[inline(never)]
fn sub_fold_u32_runtime(a: &[u32], _b: &[u32], _ix: &[usize], _z: &mut [u32], n: usize) -> u64 {
    let mut v = 0u32;
    for i in 0..n {
        let x: u32 = a[i];
        v = v.wrapping_sub(x);
    }
    bits_u32(v)
}

#[inline(never)]
fn sub_fold_u32_stride2_runtime(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    _z: &mut [u32],
    n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..n {
        let x: u32 = a[i * 2];
        v = v.wrapping_sub(x);
    }
    bits_u32(v)
}

#[inline(never)]
fn sub_fold_u32_stride4_runtime(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    _z: &mut [u32],
    n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..n {
        let x: u32 = a[i * 4];
        v = v.wrapping_sub(x);
    }
    bits_u32(v)
}

#[inline(never)]
fn sub_fold_u64_2d_fixed(a: &[u64], _b: &[u64], _ix: &[usize], _z: &mut [u64], _n: usize) -> u64 {
    let mut v = 0u64;
    for row in 0..8192 / 64 {
        for col in 0..64 {
            let x: u64 = a[col * (8192 / 64) + row];
            v = v.wrapping_sub(x);
        }
    }
    bits_u64(v)
}

#[inline(never)]
fn sub_fold_u8_fixed(a: &[u8], _b: &[u8], _ix: &[usize], _z: &mut [u8], _n: usize) -> u64 {
    let mut v = 0u8;
    for i in 0..8192 {
        let x: u8 = a[i];
        v = v.wrapping_sub(x);
    }
    bits_u8(v)
}

#[inline(never)]
fn sub_fold_u8_u32_fixed(a: &[u8], _b: &[u8], _ix: &[usize], _z: &mut [u32], _n: usize) -> u64 {
    let mut v = 0u32;
    for i in 0..8192 {
        let x: u32 = a[i] as u32;
        v = v.wrapping_sub(x);
    }
    bits_u32(v)
}

#[inline(never)]
fn sub_map_f32_overlap_fixed(
    a: &[f32],
    _b: &[f32],
    _ix: &[usize],
    z: &mut [f32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: f32 = a[i];
        let y: f32 = z[i + 1];
        z[i] = x - y;
    }
    0
}

#[inline(never)]
fn sub_map_f32_stride2_fixed(a: &[f32], b: &[f32], _ix: &[usize], z: &mut [f32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: f32 = a[i * 2];
        let y: f32 = b[i];
        z[i] = x - y;
    }
    0
}

#[inline(never)]
fn sub_map_f64_batch(a: &[f64], b: &[f64], _ix: &[usize], z: &mut [f64], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: f64 = a[i];
        let y: f64 = b[i];
        z[i] = x - y;
        let i = j * 4 + 1;
        let x: f64 = a[i];
        let y: f64 = b[i];
        z[i] = x - y;
        let i = j * 4 + 2;
        let x: f64 = a[i];
        let y: f64 = b[i];
        z[i] = x - y;
        let i = j * 4 + 3;
        let x: f64 = a[i];
        let y: f64 = b[i];
        z[i] = x - y;
    }
    0
}

#[inline(never)]
fn sub_map_f64_stride2_fixed(a: &[f64], b: &[f64], _ix: &[usize], z: &mut [f64], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: f64 = a[i * 2];
        let y: f64 = b[i];
        z[i] = x - y;
    }
    0
}

#[inline(never)]
fn sub_map_u16_2d_fixed(a: &[u16], b: &[u16], _ix: &[usize], z: &mut [u16], _n: usize) -> u64 {
    for row in 0..8192 / 64 {
        for col in 0..64 {
            let i = row * 64 + col;
            let x: u16 = a[col * (8192 / 64) + row];
            let y: u16 = b[i];
            z[i] = x.wrapping_sub(y);
        }
    }
    0
}

#[inline(never)]
fn sub_map_u16_early_runtime(a: &[u16], b: &[u16], _ix: &[usize], z: &mut [u16], n: usize) -> u64 {
    for i in 0..n {
        if a[i] > 126u16 {
            break;
        }
        let x: u16 = a[i];
        let y: u16 = b[i];
        z[i] = x.wrapping_sub(y);
    }
    0
}

#[inline(never)]
fn sub_map_u16_u8_fixed(a: &[u16], b: &[u16], _ix: &[usize], z: &mut [u8], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u16 = a[i];
        let y: u16 = b[i];
        z[i] = (x.wrapping_sub(y)) as u8;
    }
    0
}

#[inline(never)]
fn sub_map_u32_2d_fixed(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for row in 0..8192 / 64 {
        for col in 0..64 {
            let i = row * 64 + col;
            let x: u32 = a[col * (8192 / 64) + row];
            let y: u32 = b[i];
            z[i] = x.wrapping_sub(y);
        }
    }
    0
}

#[inline(never)]
fn sub_map_u32_early_runtime(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u32], n: usize) -> u64 {
    for i in 0..n {
        if a[i] > 126u32 {
            break;
        }
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x.wrapping_sub(y);
    }
    0
}

#[inline(never)]
fn sub_map_u32_fixed(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x.wrapping_sub(y);
    }
    0
}

#[inline(never)]
fn sub_map_u32_overlap_conditional_fixed(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        if a[i] > 63u32 {
            let x: u32 = a[i];
            let y: u32 = z[i + 1];
            z[i] = x.wrapping_sub(y);
        }
    }
    0
}

#[inline(never)]
fn sub_map_u32_overlap_fixed(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i];
        let y: u32 = z[i + 1];
        z[i] = x.wrapping_sub(y);
    }
    0
}

#[inline(never)]
fn sub_map_u32_runtime(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u32], n: usize) -> u64 {
    for i in 0..n {
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x.wrapping_sub(y);
    }
    0
}

#[inline(never)]
fn sub_map_u32_stride3_fixed(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i * 3];
        let y: u32 = b[i];
        z[i] = x.wrapping_sub(y);
    }
    0
}

#[inline(never)]
fn sub_map_u32_u16_fixed(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u16], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = (x.wrapping_sub(y)) as u16;
    }
    0
}

#[inline(never)]
fn sub_map_u32_u8_fixed(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u8], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = (x.wrapping_sub(y)) as u8;
    }
    0
}

#[inline(never)]
fn sub_map_u8_2d_fixed(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u8], _n: usize) -> u64 {
    for row in 0..8192 / 64 {
        for col in 0..64 {
            let i = row * 64 + col;
            let x: u8 = a[col * (8192 / 64) + row];
            let y: u8 = b[i];
            z[i] = x.wrapping_sub(y);
        }
    }
    0
}

#[inline(never)]
fn sub_map_u8_early_runtime(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u8], n: usize) -> u64 {
    for i in 0..n {
        if a[i] > 126u8 {
            break;
        }
        let x: u8 = a[i];
        let y: u8 = b[i];
        z[i] = x.wrapping_sub(y);
    }
    0
}

#[inline(never)]
fn sub_map_u8_u16_early_batch(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u16], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        if a[i] > 126u8 {
            break;
        }
        let x: u16 = a[i] as u16;
        let y: u16 = b[i] as u16;
        z[i] = x.wrapping_sub(y);
        let i = j * 4 + 1;
        if a[i] > 126u8 {
            break;
        }
        let x: u16 = a[i] as u16;
        let y: u16 = b[i] as u16;
        z[i] = x.wrapping_sub(y);
        let i = j * 4 + 2;
        if a[i] > 126u8 {
            break;
        }
        let x: u16 = a[i] as u16;
        let y: u16 = b[i] as u16;
        z[i] = x.wrapping_sub(y);
        let i = j * 4 + 3;
        if a[i] > 126u8 {
            break;
        }
        let x: u16 = a[i] as u16;
        let y: u16 = b[i] as u16;
        z[i] = x.wrapping_sub(y);
    }
    0
}

#[inline(never)]
fn sub_map_u8_u16_fixed(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u16], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u16 = a[i] as u16;
        let y: u16 = b[i] as u16;
        z[i] = x.wrapping_sub(y);
    }
    0
}

#[inline(never)]
fn sub_scan_u32_stride2_fixed(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    _n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..8192 {
        let x: u32 = a[i * 2];
        v = v.wrapping_sub(x);
        z[i] = v;
    }
    0
}

#[inline(never)]
fn sub_scan_u32_u16_stride2_fixed(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    z: &mut [u16],
    _n: usize,
) -> u64 {
    let mut v = 0u16;
    for i in 0..8192 {
        let x: u16 = a[i * 2] as u16;
        v = v.wrapping_sub(x);
        z[i] = v;
    }
    0
}

#[inline(never)]
fn udiv_map_u16_batch(a: &[u16], b: &[u16], _ix: &[usize], z: &mut [u16], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: u16 = a[i];
        let y: u16 = b[i];
        z[i] = x / y;
        let i = j * 4 + 1;
        let x: u16 = a[i];
        let y: u16 = b[i];
        z[i] = x / y;
        let i = j * 4 + 2;
        let x: u16 = a[i];
        let y: u16 = b[i];
        z[i] = x / y;
        let i = j * 4 + 3;
        let x: u16 = a[i];
        let y: u16 = b[i];
        z[i] = x / y;
    }
    0
}

#[inline(never)]
fn xor_fold_u32_fixed(a: &[u32], _b: &[u32], _ix: &[usize], _z: &mut [u32], _n: usize) -> u64 {
    let mut v = 0u32;
    for i in 0..8192 {
        let x: u32 = a[i];
        v = v ^ x;
    }
    bits_u32(v)
}

#[inline(never)]
fn xor_fold_u32_u8_stride2_fixed(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    _z: &mut [u8],
    _n: usize,
) -> u64 {
    let mut v = 0u8;
    for i in 0..8192 {
        let x: u8 = a[i * 2] as u8;
        v = v ^ x;
    }
    bits_u8(v)
}

#[inline(never)]
fn xor_map_u16_fixed(a: &[u16], b: &[u16], _ix: &[usize], z: &mut [u16], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u16 = a[i];
        let y: u16 = b[i];
        z[i] = x ^ y;
    }
    0
}

#[inline(never)]
fn xor_map_u32_batch(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x ^ y;
        let i = j * 4 + 1;
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x ^ y;
        let i = j * 4 + 2;
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x ^ y;
        let i = j * 4 + 3;
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x ^ y;
    }
    0
}

#[inline(never)]
fn xor_map_u32_early_runtime(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u32], n: usize) -> u64 {
    for i in 0..n {
        if a[i] > 126u32 {
            break;
        }
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x ^ y;
    }
    0
}

#[inline(never)]
fn xor_map_u32_fixed(a: &[u32], b: &[u32], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i];
        let y: u32 = b[i];
        z[i] = x ^ y;
    }
    0
}

#[inline(never)]
fn xor_map_u8_fixed(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u8], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u8 = a[i];
        let y: u8 = b[i];
        z[i] = x ^ y;
    }
    0
}

#[inline(never)]
fn xor_map_u8_overlap_runtime(a: &[u8], _b: &[u8], _ix: &[usize], z: &mut [u8], n: usize) -> u64 {
    for i in 0..n {
        let x: u8 = a[i];
        let y: u8 = z[i + 1];
        z[i] = x ^ y;
    }
    0
}

#[inline(never)]
fn xor_map_u8_u32_batch(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: u32 = a[i] as u32;
        let y: u32 = b[i] as u32;
        z[i] = x ^ y;
        let i = j * 4 + 1;
        let x: u32 = a[i] as u32;
        let y: u32 = b[i] as u32;
        z[i] = x ^ y;
        let i = j * 4 + 2;
        let x: u32 = a[i] as u32;
        let y: u32 = b[i] as u32;
        z[i] = x ^ y;
        let i = j * 4 + 3;
        let x: u32 = a[i] as u32;
        let y: u32 = b[i] as u32;
        z[i] = x ^ y;
    }
    0
}

#[inline(never)]
fn xor_map_u8_u32_fixed(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i] as u32;
        let y: u32 = b[i] as u32;
        z[i] = x ^ y;
    }
    0
}

#[inline(never)]
fn zero_map_u16_u32_fixed(a: &[u16], _b: &[u16], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i] as u32;
        z[i] = x;
    }
    0
}

#[inline(never)]
fn zero_map_u16_u32_runtime(a: &[u16], _b: &[u16], _ix: &[usize], z: &mut [u32], n: usize) -> u64 {
    for i in 0..n {
        let x: u32 = a[i] as u32;
        z[i] = x;
    }
    0
}

#[inline(never)]
fn zero_map_u16_u32_stride4_fixed(
    a: &[u16],
    _b: &[u16],
    _ix: &[usize],
    z: &mut [u32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i * 4] as u32;
        z[i] = x;
    }
    0
}

#[inline(never)]
fn zero_map_u16_u64_stride2_fixed(
    a: &[u16],
    _b: &[u16],
    _ix: &[usize],
    z: &mut [u64],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: u64 = a[i * 2] as u64;
        z[i] = x;
    }
    0
}

#[inline(never)]
fn zero_map_u8_u16_runtime(a: &[u8], _b: &[u8], _ix: &[usize], z: &mut [u16], n: usize) -> u64 {
    for i in 0..n {
        let x: u16 = a[i] as u16;
        z[i] = x;
    }
    0
}

#[inline(never)]
fn zero_map_u8_u32_batch(a: &[u8], _b: &[u8], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: u32 = a[i] as u32;
        z[i] = x;
        let i = j * 4 + 1;
        let x: u32 = a[i] as u32;
        z[i] = x;
        let i = j * 4 + 2;
        let x: u32 = a[i] as u32;
        z[i] = x;
        let i = j * 4 + 3;
        let x: u32 = a[i] as u32;
        z[i] = x;
    }
    0
}

#[inline(never)]
fn zero_map_u8_u32_stride4_fixed(
    a: &[u8],
    _b: &[u8],
    _ix: &[usize],
    z: &mut [u32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: u32 = a[i * 4] as u32;
        z[i] = x;
    }
    0
}

#[inline(never)]
fn add_fold_f32_batch(a: &[f32], _b: &[f32], _ix: &[usize], _z: &mut [f32], _n: usize) -> u64 {
    let mut v = 0.0f32;
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: f32 = a[i];
        v = v + x;
        let i = j * 4 + 1;
        let x: f32 = a[i];
        v = v + x;
        let i = j * 4 + 2;
        let x: f32 = a[i];
        v = v + x;
        let i = j * 4 + 3;
        let x: f32 = a[i];
        v = v + x;
    }
    bits_f32(v)
}

#[inline(never)]
fn allset_fold_u16_u8_runtime(
    a: &[u16],
    _b: &[u16],
    _ix: &[usize],
    _z: &mut [u8],
    n: usize,
) -> u64 {
    let mut v = 1u8;
    for i in 0..n {
        let flag = if a[i] != 1u16 { 1u8 } else { 0u8 };
        v = v & flag;
    }
    bits_u8(v)
}

#[inline(never)]
fn allset_fold_u32_u8_runtime(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    _z: &mut [u8],
    n: usize,
) -> u64 {
    let mut v = 1u8;
    for i in 0..n {
        let flag = if a[i] != 1u32 { 1u8 } else { 0u8 };
        v = v & flag;
    }
    bits_u8(v)
}

#[inline(never)]
fn allset_fold_u64_u8_runtime(
    a: &[u64],
    _b: &[u64],
    _ix: &[usize],
    _z: &mut [u8],
    n: usize,
) -> u64 {
    let mut v = 1u8;
    for i in 0..n {
        let flag = if a[i] != 1u64 { 1u8 } else { 0u8 };
        v = v & flag;
    }
    bits_u8(v)
}

#[inline(never)]
fn allset_fold_u8_runtime(a: &[u8], _b: &[u8], _ix: &[usize], _z: &mut [u8], n: usize) -> u64 {
    let mut v = 1u8;
    for i in 0..n {
        let flag = if a[i] != 1u8 { 1u8 } else { 0u8 };
        v = v & flag;
    }
    bits_u8(v)
}

#[inline(never)]
fn avg_map_i8_conditional_fixed(a: &[i8], b: &[i8], _ix: &[usize], z: &mut [i8], _n: usize) -> u64 {
    for i in 0..8192 {
        if a[i] > 63i8 {
            let x: i8 = a[i];
            let y: i8 = b[i];
            z[i] = (x & y) + ((x ^ y) >> 1);
        }
    }
    0
}

#[inline(never)]
fn avg_map_i8_fixed(a: &[i8], b: &[i8], _ix: &[usize], z: &mut [i8], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: i8 = a[i];
        let y: i8 = b[i];
        z[i] = (x & y) + ((x ^ y) >> 1);
    }
    0
}

#[inline(never)]
fn axpy_map_f32_fixed(a: &[f32], b: &[f32], _ix: &[usize], z: &mut [f32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x = a[i];
        let y = b[i];
        let k: f32 = i as f32;
        z[i] = x + y * (k + 1.0);
    }
    0
}

#[inline(never)]
fn biasavg_map_i8_fixed(a: &[i8], b: &[i8], _ix: &[usize], z: &mut [i8], _n: usize) -> u64 {
    for i in 0..8192 {
        let x = a[i];
        let y = b[i];
        let left: i32 = x as i32;
        let right: i32 = y as i32;
        z[i] = ((left + right + 2) >> 1) as i8;
    }
    0
}

#[inline(never)]
fn biasavg_map_u8_fixed(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u8], _n: usize) -> u64 {
    for i in 0..8192 {
        let x = a[i];
        let y = b[i];
        let left: i32 = x as i32;
        let right: i32 = y as i32;
        z[i] = ((left + right + 2) >> 1) as u8;
    }
    0
}

#[inline(never)]
fn broadcast_fold_f64_runtime(
    a: &[f64],
    _b: &[f64],
    _ix: &[usize],
    _z: &mut [f64],
    n: usize,
) -> u64 {
    let mut v = 0.0f64;
    for _ in 0..n {
        v = v + a[0];
    }
    bits_f64(v)
}

#[inline(never)]
fn broadcast_fold_u32_runtime(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    _z: &mut [u32],
    n: usize,
) -> u64 {
    let mut v = 0u32;
    for _ in 0..n {
        v = v.wrapping_add(a[0]);
    }
    bits_u32(v)
}

#[inline(never)]
fn cadd_map_f32_stride2_fixed(
    a: &[f32],
    b: &[f32],
    _ix: &[usize],
    z: &mut [f32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let p = i * 2;
        let x = a[p];
        let y = a[p + 1];
        let u = b[p];
        let w = b[p + 1];
        z[p] = x + u;
        z[p + 1] = y + w;
    }
    0
}

#[inline(never)]
fn cadd_map_f64_stride2_fixed(
    a: &[f64],
    b: &[f64],
    _ix: &[usize],
    z: &mut [f64],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let p = i * 2;
        let x = a[p];
        let y = a[p + 1];
        let u = b[p];
        let w = b[p + 1];
        z[p] = x + u;
        z[p + 1] = y + w;
    }
    0
}

#[inline(never)]
fn ceil_map_f32_fixed(a: &[f32], _b: &[f32], _ix: &[usize], z: &mut [f32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x = a[i];
        let q = x / 7.0f32;
        z[i] = q.ceil();
    }
    0
}

#[inline(never)]
fn ceil_map_f64_fixed(a: &[f64], _b: &[f64], _ix: &[usize], z: &mut [f64], _n: usize) -> u64 {
    for i in 0..8192 {
        let x = a[i];
        let q = x / 7.0f64;
        z[i] = q.ceil();
    }
    0
}

#[inline(never)]
fn ceilavg_map_i8_fixed(a: &[i8], b: &[i8], _ix: &[usize], z: &mut [i8], _n: usize) -> u64 {
    for i in 0..8192 {
        let x = a[i];
        let y = b[i];
        let left: i32 = x as i32;
        let right: i32 = y as i32;
        z[i] = ((left + right + 1) >> 1) as i8;
    }
    0
}

#[inline(never)]
fn ceilavg_map_u8_fixed(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u8], _n: usize) -> u64 {
    for i in 0..8192 {
        let x = a[i];
        let y = b[i];
        let left: i32 = x as i32;
        let right: i32 = y as i32;
        z[i] = ((left + right + 1) >> 1) as u8;
    }
    0
}

#[inline(never)]
fn ceilavg_map_u8_u16_conditional_fixed(
    a: &[u8],
    b: &[u8],
    _ix: &[usize],
    z: &mut [u16],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        if a[i] > 63u8 {
            let x = a[i];
            let y = b[i];
            let left: i32 = x as i32;
            let right: i32 = y as i32;
            z[i] = ((left + right + 1) >> 1) as u16;
        }
    }
    0
}

#[inline(never)]
fn cmla_map_f32_stride2_fixed(
    a: &[f32],
    b: &[f32],
    _ix: &[usize],
    z: &mut [f32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let p = i * 2;
        let x = a[p];
        let y = a[p + 1];
        let u = b[p];
        let w = b[p + 1];
        z[p] = z[p] + (x * u - y * w);
        z[p + 1] = z[p + 1] + (x * w + y * u);
    }
    0
}

#[inline(never)]
fn cmla_map_f64_stride2_fixed(
    a: &[f64],
    b: &[f64],
    _ix: &[usize],
    z: &mut [f64],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let p = i * 2;
        let x = a[p];
        let y = a[p + 1];
        let u = b[p];
        let w = b[p + 1];
        z[p] = z[p] + (x * u - y * w);
        z[p + 1] = z[p + 1] + (x * w + y * u);
    }
    0
}

#[inline(never)]
fn cmls_map_f32_stride2_fixed(
    a: &[f32],
    b: &[f32],
    _ix: &[usize],
    z: &mut [f32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let p = i * 2;
        let x = a[p];
        let y = a[p + 1];
        let u = b[p];
        let w = b[p + 1];
        z[p] = z[p] - (x * u - y * w);
        z[p + 1] = z[p + 1] - (x * w + y * u);
    }
    0
}

#[inline(never)]
fn cmls_map_f64_stride2_fixed(
    a: &[f64],
    b: &[f64],
    _ix: &[usize],
    z: &mut [f64],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let p = i * 2;
        let x = a[p];
        let y = a[p + 1];
        let u = b[p];
        let w = b[p + 1];
        z[p] = z[p] - (x * u - y * w);
        z[p + 1] = z[p + 1] - (x * w + y * u);
    }
    0
}

#[inline(never)]
fn cmul_map_f32_stride2_fixed(
    a: &[f32],
    b: &[f32],
    _ix: &[usize],
    z: &mut [f32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let p = i * 2;
        let x = a[p];
        let y = a[p + 1];
        let u = b[p];
        let w = b[p + 1];
        z[p] = x * u - y * w;
        z[p + 1] = x * w + y * u;
    }
    0
}

#[inline(never)]
fn cmul_map_f64_stride2_fixed(
    a: &[f64],
    b: &[f64],
    _ix: &[usize],
    z: &mut [f64],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let p = i * 2;
        let x = a[p];
        let y = a[p + 1];
        let u = b[p];
        let w = b[p + 1];
        z[p] = x * u - y * w;
        z[p + 1] = x * w + y * u;
    }
    0
}

#[inline(never)]
fn convert_map_f32_f64_fixed(
    a: &[f32],
    _b: &[f32],
    _ix: &[usize],
    z: &mut [f64],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        z[i] = a[i] as f64;
    }
    0
}

#[inline(never)]
fn convert_map_f32_i32_fixed(
    a: &[f32],
    _b: &[f32],
    _ix: &[usize],
    z: &mut [i32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        z[i] = a[i] as i32;
    }
    0
}

#[inline(never)]
fn convert_map_f64_f32_fixed(
    a: &[f64],
    _b: &[f64],
    _ix: &[usize],
    z: &mut [f32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        z[i] = a[i] as f32;
    }
    0
}

#[inline(never)]
fn convert_map_f64_i32_fixed(
    a: &[f64],
    _b: &[f64],
    _ix: &[usize],
    z: &mut [i32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        z[i] = a[i] as i32;
    }
    0
}

#[inline(never)]
fn convert_map_i16_f32_fixed(
    a: &[i16],
    _b: &[i16],
    _ix: &[usize],
    z: &mut [f32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        z[i] = a[i] as f32;
    }
    0
}

#[inline(never)]
fn convert_map_i32_f32_fixed(
    a: &[i32],
    _b: &[i32],
    _ix: &[usize],
    z: &mut [f32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        z[i] = a[i] as f32;
    }
    0
}

#[inline(never)]
fn convert_map_i32_f64_fixed(
    a: &[i32],
    _b: &[i32],
    _ix: &[usize],
    z: &mut [f64],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        z[i] = a[i] as f64;
    }
    0
}

#[inline(never)]
fn convert_map_u16_f32_fixed(
    a: &[u16],
    _b: &[u16],
    _ix: &[usize],
    z: &mut [f32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        z[i] = a[i] as f32;
    }
    0
}

#[inline(never)]
fn convert_map_u32_f32_stride2_fixed(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    z: &mut [f32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        z[i] = a[i * 2] as f32;
    }
    0
}

#[inline(never)]
fn convert_map_u8_f32_stride3_runtime(
    a: &[u8],
    _b: &[u8],
    _ix: &[usize],
    z: &mut [f32],
    n: usize,
) -> u64 {
    for i in 0..n {
        z[i] = a[i * 3] as f32;
    }
    0
}

#[inline(never)]
fn ctpop_map_u32_batch(a: &[u32], _b: &[u32], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: u32 = a[i];
        z[i] = x.count_ones();
        let i = j * 4 + 1;
        let x: u32 = a[i];
        z[i] = x.count_ones();
        let i = j * 4 + 2;
        let x: u32 = a[i];
        z[i] = x.count_ones();
        let i = j * 4 + 3;
        let x: u32 = a[i];
        z[i] = x.count_ones();
    }
    0
}

#[inline(never)]
fn ctz_map_u32_fixed(a: &[u32], _b: &[u32], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x = a[i];
        z[i] = x.trailing_zeros();
    }
    0
}

#[inline(never)]
fn ctz_map_u64_fixed(a: &[u64], _b: &[u64], _ix: &[usize], z: &mut [u64], _n: usize) -> u64 {
    for i in 0..8192 {
        let x = a[i];
        z[i] = x.trailing_zeros() as u64;
    }
    0
}

#[inline(never)]
fn doti16viai16_fold_i16_i32_runtime(
    a: &[i16],
    b: &[i16],
    _ix: &[usize],
    _z: &mut [i32],
    n: usize,
) -> u64 {
    let mut v = 0i32;
    for i in 0..n {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let product: i16 = x.wrapping_mul(y) as i16;
        v = v.wrapping_add(product as i32);
    }
    bits_i32(v)
}

#[inline(never)]
fn doti16viai32_fold_i16_i32_runtime(
    a: &[i16],
    b: &[i16],
    _ix: &[usize],
    _z: &mut [i32],
    n: usize,
) -> u64 {
    let mut v = 0i32;
    for i in 0..n {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let product: i32 = x.wrapping_mul(y);
        v = v.wrapping_add(product);
    }
    bits_i32(v)
}

#[inline(never)]
fn doti32viai32_fold_i16_i32_runtime(
    a: &[i16],
    b: &[i32],
    _ix: &[usize],
    _z: &mut [i32],
    n: usize,
) -> u64 {
    let mut v = 0i32;
    for i in 0..n {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i];
        let product: i32 = x.wrapping_mul(y);
        v = v.wrapping_add(product);
    }
    bits_i32(v)
}

#[inline(never)]
fn doti8viai16_fold_i8_i16_runtime(
    a: &[i8],
    b: &[i8],
    _ix: &[usize],
    _z: &mut [i16],
    n: usize,
) -> u64 {
    let mut v = 0i16;
    for i in 0..n {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let product: i16 = x.wrapping_mul(y) as i16;
        v = v.wrapping_add(product);
    }
    bits_i16(v)
}

#[inline(never)]
fn doti8viai16_fold_i8_i32_fixed(
    a: &[i8],
    b: &[i8],
    _ix: &[usize],
    _z: &mut [i32],
    _n: usize,
) -> u64 {
    let mut v = 0i32;
    for i in 0..8192 {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let product: i16 = x.wrapping_mul(y) as i16;
        v = v.wrapping_add(product as i32);
    }
    bits_i32(v)
}

#[inline(never)]
fn doti8viai16_fold_i8_i32_runtime(
    a: &[i8],
    b: &[i8],
    _ix: &[usize],
    _z: &mut [i32],
    n: usize,
) -> u64 {
    let mut v = 0i32;
    for i in 0..n {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let product: i16 = x.wrapping_mul(y) as i16;
        v = v.wrapping_add(product as i32);
    }
    bits_i32(v)
}

#[inline(never)]
fn doti8viai16_fold_i8_u32_fixed(
    a: &[i8],
    b: &[i8],
    _ix: &[usize],
    _z: &mut [u32],
    _n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..8192 {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let product: i16 = x.wrapping_mul(y) as i16;
        let signed: i32 = product as i32;
        v = v.wrapping_add(signed as u32);
    }
    bits_u32(v)
}

#[inline(never)]
fn doti8viai16_fold_u8_i32_fixed(
    a: &[u8],
    b: &[i8],
    _ix: &[usize],
    _z: &mut [i32],
    _n: usize,
) -> u64 {
    let mut v = 0i32;
    for i in 0..8192 {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let product: i16 = x.wrapping_mul(y) as i16;
        v = v.wrapping_add(product as i32);
    }
    bits_i32(v)
}

#[inline(never)]
fn doti8viai16_fold_u8_u32_fixed(
    a: &[u8],
    b: &[i8],
    _ix: &[usize],
    _z: &mut [u32],
    _n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..8192 {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let product: i16 = x.wrapping_mul(y) as i16;
        let signed: i32 = product as i32;
        v = v.wrapping_add(signed as u32);
    }
    bits_u32(v)
}

#[inline(never)]
fn doti8viai32_fold_i8_i32_runtime(
    a: &[i8],
    b: &[i8],
    _ix: &[usize],
    _z: &mut [i32],
    n: usize,
) -> u64 {
    let mut v = 0i32;
    for i in 0..n {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let product: i32 = x.wrapping_mul(y);
        v = v.wrapping_add(product);
    }
    bits_i32(v)
}

#[inline(never)]
fn doti8viau16_fold_i8_i32_fixed(
    a: &[i8],
    b: &[i8],
    _ix: &[usize],
    _z: &mut [i32],
    _n: usize,
) -> u64 {
    let mut v = 0i32;
    for i in 0..8192 {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let product: u16 = x.wrapping_mul(y) as u16;
        v = v.wrapping_add(product as i32);
    }
    bits_i32(v)
}

#[inline(never)]
fn doti8viau16_fold_i8_u32_fixed(
    a: &[i8],
    b: &[i8],
    _ix: &[usize],
    _z: &mut [u32],
    _n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..8192 {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let product: u16 = x.wrapping_mul(y) as u16;
        v = v.wrapping_add(product as u32);
    }
    bits_u32(v)
}

#[inline(never)]
fn doti8viau16_fold_u8_i32_fixed(
    a: &[u8],
    b: &[i8],
    _ix: &[usize],
    _z: &mut [i32],
    _n: usize,
) -> u64 {
    let mut v = 0i32;
    for i in 0..8192 {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let product: u16 = x.wrapping_mul(y) as u16;
        v = v.wrapping_add(product as i32);
    }
    bits_i32(v)
}

#[inline(never)]
fn doti8viau16_fold_u8_u32_fixed(
    a: &[u8],
    b: &[i8],
    _ix: &[usize],
    _z: &mut [u32],
    _n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..8192 {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let product: u16 = x.wrapping_mul(y) as u16;
        v = v.wrapping_add(product as u32);
    }
    bits_u32(v)
}

#[inline(never)]
fn dotu16viai32_fold_i8_u64_fixed(
    a: &[i8],
    b: &[u16],
    _ix: &[usize],
    _z: &mut [u64],
    _n: usize,
) -> u64 {
    let mut v = 0u64;
    for i in 0..8192 {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let product: i32 = x.wrapping_mul(y);
        let signed: i64 = product as i64;
        v = v.wrapping_add(signed as u64);
    }
    bits_u64(v)
}

#[inline(never)]
fn dotu16viai64_fold_i8_u64_fixed(
    a: &[i8],
    b: &[u16],
    _ix: &[usize],
    _z: &mut [u64],
    _n: usize,
) -> u64 {
    let mut v = 0u64;
    for i in 0..8192 {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let product: i64 = x.wrapping_mul(y) as i64;
        v = v.wrapping_add(product as u64);
    }
    bits_u64(v)
}

#[inline(never)]
fn dotu16viau16_fold_u16_u32_runtime(
    a: &[u16],
    b: &[u16],
    _ix: &[usize],
    _z: &mut [u32],
    n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..n {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let product: u16 = x.wrapping_mul(y) as u16;
        v = v.wrapping_add(product as u32);
    }
    bits_u32(v)
}

#[inline(never)]
fn dotu16viau32_fold_i8_u64_fixed(
    a: &[i8],
    b: &[u16],
    _ix: &[usize],
    _z: &mut [u64],
    _n: usize,
) -> u64 {
    let mut v = 0u64;
    for i in 0..8192 {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let product: u32 = x.wrapping_mul(y) as u32;
        v = v.wrapping_add(product as u64);
    }
    bits_u64(v)
}

#[inline(never)]
fn dotu16viau32_fold_u16_u32_runtime(
    a: &[u16],
    b: &[u16],
    _ix: &[usize],
    _z: &mut [u32],
    n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..n {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let product: u32 = x.wrapping_mul(y) as u32;
        v = v.wrapping_add(product);
    }
    bits_u32(v)
}

#[inline(never)]
fn dotu8viai16_fold_i8_i32_fixed(
    a: &[i8],
    b: &[u8],
    _ix: &[usize],
    _z: &mut [i32],
    _n: usize,
) -> u64 {
    let mut v = 0i32;
    for i in 0..8192 {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let product: i16 = x.wrapping_mul(y) as i16;
        v = v.wrapping_add(product as i32);
    }
    bits_i32(v)
}

#[inline(never)]
fn dotu8viai16_fold_i8_u32_fixed(
    a: &[i8],
    b: &[u8],
    _ix: &[usize],
    _z: &mut [u32],
    _n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..8192 {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let product: i16 = x.wrapping_mul(y) as i16;
        let signed: i32 = product as i32;
        v = v.wrapping_add(signed as u32);
    }
    bits_u32(v)
}

#[inline(never)]
fn dotu8viai16_fold_u8_i32_fixed(
    a: &[u8],
    b: &[u8],
    _ix: &[usize],
    _z: &mut [i32],
    _n: usize,
) -> u64 {
    let mut v = 0i32;
    for i in 0..8192 {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let product: i16 = x.wrapping_mul(y) as i16;
        v = v.wrapping_add(product as i32);
    }
    bits_i32(v)
}

#[inline(never)]
fn dotu8viai16_fold_u8_u32_fixed(
    a: &[u8],
    b: &[u8],
    _ix: &[usize],
    _z: &mut [u32],
    _n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..8192 {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let product: i16 = x.wrapping_mul(y) as i16;
        let signed: i32 = product as i32;
        v = v.wrapping_add(signed as u32);
    }
    bits_u32(v)
}

#[inline(never)]
fn dotu8viai32_fold_i8_u32_fixed(
    a: &[i8],
    b: &[u8],
    _ix: &[usize],
    _z: &mut [u32],
    _n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..8192 {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let product: i32 = x.wrapping_mul(y);
        v = v.wrapping_add(product as u32);
    }
    bits_u32(v)
}

#[inline(never)]
fn dotu8viai64_fold_i16_u64_fixed(
    a: &[i16],
    b: &[u8],
    _ix: &[usize],
    _z: &mut [u64],
    _n: usize,
) -> u64 {
    let mut v = 0u64;
    for i in 0..8192 {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let product: i64 = x.wrapping_mul(y) as i64;
        v = v.wrapping_add(product as u64);
    }
    bits_u64(v)
}

#[inline(never)]
fn dotu8viau16_fold_i8_i32_fixed(
    a: &[i8],
    b: &[u8],
    _ix: &[usize],
    _z: &mut [i32],
    _n: usize,
) -> u64 {
    let mut v = 0i32;
    for i in 0..8192 {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let product: u16 = x.wrapping_mul(y) as u16;
        v = v.wrapping_add(product as i32);
    }
    bits_i32(v)
}

#[inline(never)]
fn dotu8viau16_fold_i8_u32_fixed(
    a: &[i8],
    b: &[u8],
    _ix: &[usize],
    _z: &mut [u32],
    _n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..8192 {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let product: u16 = x.wrapping_mul(y) as u16;
        v = v.wrapping_add(product as u32);
    }
    bits_u32(v)
}

#[inline(never)]
fn dotu8viau16_fold_u8_i32_fixed(
    a: &[u8],
    b: &[u8],
    _ix: &[usize],
    _z: &mut [i32],
    _n: usize,
) -> u64 {
    let mut v = 0i32;
    for i in 0..8192 {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let product: u16 = x.wrapping_mul(y) as u16;
        v = v.wrapping_add(product as i32);
    }
    bits_i32(v)
}

#[inline(never)]
fn dotu8viau16_fold_u8_u16_runtime(
    a: &[u8],
    b: &[u8],
    _ix: &[usize],
    _z: &mut [u16],
    n: usize,
) -> u64 {
    let mut v = 0u16;
    for i in 0..n {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let product: u16 = x.wrapping_mul(y) as u16;
        v = v.wrapping_add(product);
    }
    bits_u16(v)
}

#[inline(never)]
fn dotu8viau16_fold_u8_u32_fixed(
    a: &[u8],
    b: &[u8],
    _ix: &[usize],
    _z: &mut [u32],
    _n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..8192 {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let product: u16 = x.wrapping_mul(y) as u16;
        v = v.wrapping_add(product as u32);
    }
    bits_u32(v)
}

#[inline(never)]
fn dotu8viau16_fold_u8_u32_runtime(
    a: &[u8],
    b: &[u8],
    _ix: &[usize],
    _z: &mut [u32],
    n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..n {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let product: u16 = x.wrapping_mul(y) as u16;
        v = v.wrapping_add(product as u32);
    }
    bits_u32(v)
}

#[inline(never)]
fn dotu8viau32_fold_i8_u32_fixed(
    a: &[i8],
    b: &[u8],
    _ix: &[usize],
    _z: &mut [u32],
    _n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..8192 {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let product: u32 = x.wrapping_mul(y) as u32;
        v = v.wrapping_add(product);
    }
    bits_u32(v)
}

#[inline(never)]
fn doubling_fold_u64_runtime(
    a: &[u64],
    _b: &[u64],
    _ix: &[usize],
    _z: &mut [u64],
    n: usize,
) -> u64 {
    let mut v = a[0];
    for _ in 0..n {
        v = v.wrapping_add(v);
    }
    bits_u64(v)
}

#[inline(never)]
fn equal_map_u8_conditional_fixed(
    a: &[u8],
    b: &[u8],
    _ix: &[usize],
    z: &mut [u8],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x = a[i];
        let y = b[i];
        z[i] = if x == y { 1u8 } else { 0u8 };
    }
    0
}

#[inline(never)]
fn even_map_f32_fixed(a: &[f32], _b: &[f32], _ix: &[usize], z: &mut [f32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x = a[i];
        let q = x / 7.0f32;
        z[i] = q.round_ties_even();
    }
    0
}

#[inline(never)]
fn even_map_f64_fixed(a: &[f64], _b: &[f64], _ix: &[usize], z: &mut [f64], _n: usize) -> u64 {
    for i in 0..8192 {
        let x = a[i];
        let q = x / 7.0f64;
        z[i] = q.round_ties_even();
    }
    0
}

#[inline(never)]
fn field31_fold_u32_fixed(a: &[u32], _b: &[u32], _ix: &[usize], _z: &mut [u32], _n: usize) -> u64 {
    let mut v = 0u32;
    for i in 0..8192 {
        v = v.wrapping_add(a[i] & 2147483647);
    }
    bits_u32(v)
}

#[inline(never)]
fn field4_fold_u32_fixed(a: &[u32], _b: &[u32], _ix: &[usize], _z: &mut [u32], _n: usize) -> u64 {
    let mut v = 0u32;
    for i in 0..8192 {
        v = v.wrapping_add(a[i] & 15);
    }
    bits_u32(v)
}

#[inline(never)]
fn field8_fold_u32_fixed(a: &[u32], _b: &[u32], _ix: &[usize], _z: &mut [u32], _n: usize) -> u64 {
    let mut v = 0u32;
    for i in 0..8192 {
        v = v.wrapping_add(a[i] & 255);
    }
    bits_u32(v)
}

#[inline(never)]
fn field9_fold_u32_fixed(a: &[u32], _b: &[u32], _ix: &[usize], _z: &mut [u32], _n: usize) -> u64 {
    let mut v = 0u32;
    for i in 0..8192 {
        v = v.wrapping_add(a[i] & 511);
    }
    bits_u32(v)
}

#[inline(never)]
fn floor_map_f32_fixed(a: &[f32], _b: &[f32], _ix: &[usize], z: &mut [f32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x = a[i];
        let q = x / 7.0f32;
        z[i] = q.floor();
    }
    0
}

#[inline(never)]
fn floor_map_f64_fixed(a: &[f64], _b: &[f64], _ix: &[usize], z: &mut [f64], _n: usize) -> u64 {
    for i in 0..8192 {
        let x = a[i];
        let q = x / 7.0f64;
        z[i] = q.floor();
    }
    0
}

#[inline(never)]
fn halfdiff_map_i16_runtime(a: &[i16], b: &[i16], _ix: &[usize], z: &mut [i16], n: usize) -> u64 {
    for i in 0..n {
        let x = a[i];
        let y = b[i];
        let left: i32 = x as i32;
        let right: i32 = y as i32;
        z[i] = ((left - right) >> 1) as i16;
    }
    0
}

#[inline(never)]
fn halve_map_i32_fixed(a: &[i32], _b: &[i32], _ix: &[usize], z: &mut [i32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x = a[i];
        z[i] = x / 2;
    }
    0
}

#[inline(never)]
fn indices_fold_u32_2d_fixed(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    _z: &mut [u32],
    _n: usize,
) -> u64 {
    let mut v = a[0];
    for row in 0..1024 / 64 {
        for col in 0..64 {
            let x: u32 = (row + col) as u32;
            v = v.wrapping_add(x);
        }
    }
    bits_u32(v)
}

#[inline(never)]
fn indices_fold_u32_fixed(a: &[u32], _b: &[u32], _ix: &[usize], _z: &mut [u32], _n: usize) -> u64 {
    let mut v = a[0];
    for i in 0..1024 {
        let x: u32 = (i) as u32;
        v = v.wrapping_add(x);
    }
    bits_u32(v)
}

#[inline(never)]
fn indices_fold_u32_reverse_runtime(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    _z: &mut [u32],
    n: usize,
) -> u64 {
    let mut v = a[0];
    for i in 0..n {
        let x: u32 = (n - 1 - i) as u32;
        v = v.wrapping_add(x);
    }
    bits_u32(v)
}

#[inline(never)]
fn indices_scan_u32_2d_fixed(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    _n: usize,
) -> u64 {
    let mut v = a[0];
    for row in 0..1024 / 64 {
        for col in 0..64 {
            let i = row * 64 + col;
            let x: u32 = (row + col) as u32;
            v = v.wrapping_add(x);
            z[i] = v;
        }
    }
    0
}

#[inline(never)]
fn last_fold_f32_u64_conditional_fixed(
    a: &[f32],
    _b: &[f32],
    _ix: &[usize],
    _z: &mut [u64],
    _n: usize,
) -> u64 {
    let mut v = 0u64;
    for i in 0..8192 {
        if a[i] < 63.0f32 {
            v = i as u64;
        }
    }
    bits_u64(v)
}

#[inline(never)]
fn last_fold_f64_u64_conditional_fixed(
    a: &[f64],
    _b: &[f64],
    _ix: &[usize],
    _z: &mut [u64],
    _n: usize,
) -> u64 {
    let mut v = 0u64;
    for i in 0..8192 {
        if a[i] < 63.0f64 {
            v = i as u64;
        }
    }
    bits_u64(v)
}

#[inline(never)]
fn last_fold_u32_u64_conditional_fixed(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    _z: &mut [u64],
    _n: usize,
) -> u64 {
    let mut v = 0u64;
    for i in 0..8192 {
        if a[i] < 63u32 {
            v = i as u64;
        }
    }
    bits_u64(v)
}

#[inline(never)]
fn lceil_map_f64_i64_fixed(a: &[f64], _b: &[f64], _ix: &[usize], z: &mut [i64], _n: usize) -> u64 {
    for i in 0..8192 {
        let x = a[i];
        let q = x / 7.0f64;
        z[i] = q.ceil() as i64;
    }
    0
}

#[inline(never)]
fn less_map_f32_conditional_runtime(
    a: &[f32],
    b: &[f32],
    _ix: &[usize],
    z: &mut [f32],
    n: usize,
) -> u64 {
    for i in 0..n {
        let x = a[i];
        let y = b[i];
        z[i] = if x < y { 1.0f32 } else { 0.0f32 };
    }
    0
}

#[inline(never)]
fn less_map_u32_conditional_batch(
    a: &[u32],
    b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    _n: usize,
) -> u64 {
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x = a[i];
        let y = b[i];
        z[i] = if x < y { 1u32 } else { 0u32 };
        let i = j * 4 + 1;
        let x = a[i];
        let y = b[i];
        z[i] = if x < y { 1u32 } else { 0u32 };
        let i = j * 4 + 2;
        let x = a[i];
        let y = b[i];
        z[i] = if x < y { 1u32 } else { 0u32 };
        let i = j * 4 + 3;
        let x = a[i];
        let y = b[i];
        z[i] = if x < y { 1u32 } else { 0u32 };
    }
    0
}

#[inline(never)]
fn less_map_u32_conditional_fixed(
    a: &[u32],
    b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x = a[i];
        let y = b[i];
        z[i] = if x < y { 1u32 } else { 0u32 };
    }
    0
}

#[inline(never)]
fn less_map_u32_u8_conditional_fixed(
    a: &[u32],
    b: &[u32],
    _ix: &[usize],
    z: &mut [u8],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x = a[i];
        let y = b[i];
        z[i] = if x < y { 1u8 } else { 0u8 };
    }
    0
}

#[inline(never)]
fn lfloor_map_f64_i64_fixed(a: &[f64], _b: &[f64], _ix: &[usize], z: &mut [i64], _n: usize) -> u64 {
    for i in 0..8192 {
        let x = a[i];
        let q = x / 7.0f64;
        z[i] = q.floor() as i64;
    }
    0
}

#[inline(never)]
fn madd_fold_f32_2d_fixed(a: &[f32], b: &[f32], _ix: &[usize], _z: &mut [f32], _n: usize) -> u64 {
    let mut v = 0.0f32;
    for row in 0..8192 / 64 {
        for col in 0..64 {
            let i = row * 64 + col;
            let x: f32 = a[col * (8192 / 64) + row];
            let y: f32 = b[i];
            v = v + x * y;
        }
    }
    bits_f32(v)
}

#[inline(never)]
fn madd_fold_f32_batch(a: &[f32], b: &[f32], _ix: &[usize], _z: &mut [f32], _n: usize) -> u64 {
    let mut v = 0.0f32;
    for j in 0..8192 / 4 {
        let i = j * 4 + 0;
        let x: f32 = a[i];
        let y: f32 = b[i];
        v = v + x * y;
        let i = j * 4 + 1;
        let x: f32 = a[i];
        let y: f32 = b[i];
        v = v + x * y;
        let i = j * 4 + 2;
        let x: f32 = a[i];
        let y: f32 = b[i];
        v = v + x * y;
        let i = j * 4 + 3;
        let x: f32 = a[i];
        let y: f32 = b[i];
        v = v + x * y;
    }
    bits_f32(v)
}

#[inline(never)]
fn madd_fold_i16_f32_runtime(a: &[i16], b: &[i16], _ix: &[usize], _z: &mut [f32], n: usize) -> u64 {
    let mut v = 0.0f32;
    for i in 0..n {
        let x: f32 = a[i] as f32;
        let y: f32 = b[i] as f32;
        v = v + x * y;
    }
    bits_f32(v)
}

#[inline(never)]
fn max_fold_f32_2d_conditional_fixed(
    a: &[f32],
    _b: &[f32],
    _ix: &[usize],
    _z: &mut [f32],
    _n: usize,
) -> u64 {
    let mut v = 0.0f32;
    for row in 0..8192 / 64 {
        for col in 0..64 {
            let x: f32 = a[col * (8192 / 64) + row];
            v = if x > v { x } else { v };
        }
    }
    bits_f32(v)
}

#[inline(never)]
fn maxabs_fold_f32_conditional_fixed(
    a: &[f32],
    _b: &[f32],
    _ix: &[usize],
    _z: &mut [f32],
    _n: usize,
) -> u64 {
    let mut v = 0.0f32;
    for i in 0..8192 {
        let x = a[i].abs();
        if x > v {
            v = x;
        }
    }
    bits_f32(v)
}

#[inline(never)]
fn maxabs_fold_f32_stride2_conditional_fixed(
    a: &[f32],
    _b: &[f32],
    _ix: &[usize],
    _z: &mut [f32],
    _n: usize,
) -> u64 {
    let mut v = 0.0f32;
    for i in 0..8192 {
        let x = a[i * 2].abs();
        if x > v {
            v = x;
        }
    }
    bits_f32(v)
}

#[inline(never)]
fn msub_map_f32_2d_fixed(a: &[f32], b: &[f32], _ix: &[usize], z: &mut [f32], _n: usize) -> u64 {
    for row in 0..8192 / 64 {
        for col in 0..64 {
            let i = row * 64 + col;
            let x = a[col * (8192 / 64) + row];
            let y = b[i];
            z[i] = z[i] - x * y;
        }
    }
    0
}

#[inline(never)]
fn msub_map_f64_2d_fixed(a: &[f64], b: &[f64], _ix: &[usize], z: &mut [f64], _n: usize) -> u64 {
    for row in 0..8192 / 64 {
        for col in 0..64 {
            let i = row * 64 + col;
            let x = a[col * (8192 / 64) + row];
            let y = b[i];
            z[i] = z[i] - x * y;
        }
    }
    0
}

#[inline(never)]
fn mul_map_u32_conditional_fixed(
    a: &[u32],
    b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        if a[i] > 63u32 {
            let x: u32 = a[i];
            let y: u32 = b[i];
            z[i] = x.wrapping_mul(y);
        }
    }
    0
}

#[inline(never)]
fn mulhi_map_u64_fixed(a: &[u64], b: &[u64], _ix: &[usize], z: &mut [u64], _n: usize) -> u64 {
    for i in 0..8192 {
        let x = a[i];
        let y = b[i];
        z[i] = (((x as u128) * (y as u128)) >> 64) as u64;
    }
    0
}

#[inline(never)]
fn neg_map_f64_fixed(a: &[f64], _b: &[f64], _ix: &[usize], z: &mut [f64], _n: usize) -> u64 {
    for i in 0..8192 {
        let x = a[i];
        z[i] = -x;
    }
    0
}

#[inline(never)]
fn norm_fold_u16_u32_stride2_runtime(
    a: &[u16],
    _b: &[u16],
    _ix: &[usize],
    _z: &mut [u32],
    n: usize,
) -> u64 {
    let mut v = 0u32;
    for i in 0..n {
        let x: u32 = a[i * 2] as u32;
        let y: u32 = a[i * 2 + 1] as u32;
        v = v.wrapping_add(x.wrapping_mul(x).wrapping_add(y.wrapping_mul(y)));
    }
    bits_u32(v)
}

#[inline(never)]
fn parity_fold_u16_u8_runtime(
    a: &[u16],
    _b: &[u16],
    _ix: &[usize],
    _z: &mut [u8],
    n: usize,
) -> u64 {
    let mut v = 0u8;
    for i in 0..n {
        let flag = if a[i] != 1u16 { 1u8 } else { 0u8 };
        v = v ^ flag;
    }
    bits_u8(v)
}

#[inline(never)]
fn parity_fold_u32_u8_runtime(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    _z: &mut [u8],
    n: usize,
) -> u64 {
    let mut v = 0u8;
    for i in 0..n {
        let flag = if a[i] != 1u32 { 1u8 } else { 0u8 };
        v = v ^ flag;
    }
    bits_u8(v)
}

#[inline(never)]
fn parity_fold_u64_u8_runtime(
    a: &[u64],
    _b: &[u64],
    _ix: &[usize],
    _z: &mut [u8],
    n: usize,
) -> u64 {
    let mut v = 0u8;
    for i in 0..n {
        let flag = if a[i] != 1u64 { 1u8 } else { 0u8 };
        v = v ^ flag;
    }
    bits_u8(v)
}

#[inline(never)]
fn parity_fold_u8_runtime(a: &[u8], _b: &[u8], _ix: &[usize], _z: &mut [u8], n: usize) -> u64 {
    let mut v = 0u8;
    for i in 0..n {
        let flag = if a[i] != 1u8 { 1u8 } else { 0u8 };
        v = v ^ flag;
    }
    bits_u8(v)
}

#[inline(never)]
fn power_fold_u32_runtime(a: &[u32], _b: &[u32], _ix: &[usize], _z: &mut [u32], n: usize) -> u64 {
    let mut v = 1u32;
    for _ in 0..n {
        v = v.wrapping_mul(a[0]);
    }
    bits_u32(v)
}

#[inline(never)]
fn ramp_map_f32_fixed(a: &[f32], _b: &[f32], _ix: &[usize], z: &mut [f32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x = a[i];
        let k: f32 = i as f32;
        z[i] = x * (k + 1.0);
    }
    0
}

#[inline(never)]
fn rem_map_i32_fixed(a: &[i32], b: &[i32], _ix: &[usize], z: &mut [i32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x = a[i];
        let y = b[i];
        z[i] = x % y;
    }
    0
}

#[inline(never)]
fn remainder_fold_u32_runtime(
    a: &[u32],
    _b: &[u32],
    _ix: &[usize],
    _z: &mut [u32],
    n: usize,
) -> u64 {
    let mut v = a[1];
    for _ in 0..n {
        v %= a[0];
    }
    bits_u32(v)
}

#[inline(never)]
fn rotadd_map_f32_stride2_fixed(
    a: &[f32],
    b: &[f32],
    _ix: &[usize],
    z: &mut [f32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let p = i * 2;
        let x = a[p];
        let y = a[p + 1];
        let u = b[p];
        let w = b[p + 1];
        z[p] = x - w;
        z[p + 1] = y + u;
    }
    0
}

#[inline(never)]
fn rotadd_map_f64_stride2_fixed(
    a: &[f64],
    b: &[f64],
    _ix: &[usize],
    z: &mut [f64],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let p = i * 2;
        let x = a[p];
        let y = a[p + 1];
        let u = b[p];
        let w = b[p + 1];
        z[p] = x - w;
        z[p + 1] = y + u;
    }
    0
}

#[inline(never)]
fn rotadd_map_i16_stride2_fixed(
    a: &[i16],
    b: &[i16],
    _ix: &[usize],
    z: &mut [i16],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let p = i * 2;
        let x = a[p];
        let y = a[p + 1];
        let u = b[p];
        let w = b[p + 1];
        z[p] = x.wrapping_sub(w);
        z[p + 1] = y.wrapping_add(u);
    }
    0
}

#[inline(never)]
fn rotadd_map_i32_stride2_fixed(
    a: &[i32],
    b: &[i32],
    _ix: &[usize],
    z: &mut [i32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let p = i * 2;
        let x = a[p];
        let y = a[p + 1];
        let u = b[p];
        let w = b[p + 1];
        z[p] = x.wrapping_sub(w);
        z[p + 1] = y.wrapping_add(u);
    }
    0
}

#[inline(never)]
fn rotadd_map_i64_stride2_fixed(
    a: &[i64],
    b: &[i64],
    _ix: &[usize],
    z: &mut [i64],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let p = i * 2;
        let x = a[p];
        let y = a[p + 1];
        let u = b[p];
        let w = b[p + 1];
        z[p] = x.wrapping_sub(w);
        z[p + 1] = y.wrapping_add(u);
    }
    0
}

#[inline(never)]
fn rotadd_map_i8_stride2_fixed(a: &[i8], b: &[i8], _ix: &[usize], z: &mut [i8], _n: usize) -> u64 {
    for i in 0..8192 {
        let p = i * 2;
        let x = a[p];
        let y = a[p + 1];
        let u = b[p];
        let w = b[p + 1];
        z[p] = x.wrapping_sub(w);
        z[p + 1] = y.wrapping_add(u);
    }
    0
}

#[inline(never)]
fn rotadd_map_u16_stride2_fixed(
    a: &[u16],
    b: &[u16],
    _ix: &[usize],
    z: &mut [u16],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let p = i * 2;
        let x = a[p];
        let y = a[p + 1];
        let u = b[p];
        let w = b[p + 1];
        z[p] = x.wrapping_sub(w);
        z[p + 1] = y.wrapping_add(u);
    }
    0
}

#[inline(never)]
fn rotadd_map_u32_stride2_fixed(
    a: &[u32],
    b: &[u32],
    _ix: &[usize],
    z: &mut [u32],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let p = i * 2;
        let x = a[p];
        let y = a[p + 1];
        let u = b[p];
        let w = b[p + 1];
        z[p] = x.wrapping_sub(w);
        z[p + 1] = y.wrapping_add(u);
    }
    0
}

#[inline(never)]
fn rotadd_map_u64_stride2_fixed(
    a: &[u64],
    b: &[u64],
    _ix: &[usize],
    z: &mut [u64],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let p = i * 2;
        let x = a[p];
        let y = a[p + 1];
        let u = b[p];
        let w = b[p + 1];
        z[p] = x.wrapping_sub(w);
        z[p + 1] = y.wrapping_add(u);
    }
    0
}

#[inline(never)]
fn rotadd_map_u8_stride2_fixed(a: &[u8], b: &[u8], _ix: &[usize], z: &mut [u8], _n: usize) -> u64 {
    for i in 0..8192 {
        let p = i * 2;
        let x = a[p];
        let y = a[p + 1];
        let u = b[p];
        let w = b[p + 1];
        z[p] = x.wrapping_sub(w);
        z[p + 1] = y.wrapping_add(u);
    }
    0
}

#[inline(never)]
fn round_map_f32_fixed(a: &[f32], _b: &[f32], _ix: &[usize], z: &mut [f32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x = a[i];
        let q = x / 7.0f32;
        z[i] = q.round();
    }
    0
}

#[inline(never)]
fn round_map_f64_fixed(a: &[f64], _b: &[f64], _ix: &[usize], z: &mut [f64], _n: usize) -> u64 {
    for i in 0..8192 {
        let x = a[i];
        let q = x / 7.0f64;
        z[i] = q.round();
    }
    0
}

#[inline(never)]
fn rounded_fold_f32_f64_runtime(
    a: &[f32],
    b: &[f32],
    _ix: &[usize],
    _z: &mut [f64],
    n: usize,
) -> u64 {
    let mut v = 0.0f64;
    for i in 0..n {
        v += (a[i] * b[i]) as f64;
    }
    bits_f64(v)
}

#[inline(never)]
fn sad_fold_u8_u32_runtime(a: &[u8], b: &[u8], _ix: &[usize], _z: &mut [u32], n: usize) -> u64 {
    let mut v = 0u32;
    for i in 0..n {
        let x: u32 = a[i] as u32;
        let y: u32 = b[i] as u32;
        v = v.wrapping_add(if x > y { x - y } else { y - x });
    }
    bits_u32(v)
}

#[inline(never)]
fn scale_fold_f32_fixed(a: &[f32], _b: &[f32], _ix: &[usize], _z: &mut [f32], _n: usize) -> u64 {
    let mut v = a[0];
    for _ in 0..8192 {
        v *= 0.9999f32;
    }
    bits_f32(v)
}

#[inline(never)]
fn select_map_u64_conditional_fixed(
    a: &[u64],
    b: &[u64],
    _ix: &[usize],
    z: &mut [u64],
    _n: usize,
) -> u64 {
    for i in 0..8192 {
        let x: u64 = a[i];
        let y: u64 = b[i];
        z[i] = if x > 63u64 { x } else { y };
    }
    0
}

#[inline(never)]
fn sincos_map_f32_fixed(a: &[f32], b: &[f32], _ix: &[usize], z: &mut [f32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x = a[i];
        let y = b[i];
        z[i] = ((x as f64).sin() + (y as f64).cos()) as f32;
    }
    0
}

#[inline(never)]
fn sqrt_map_f64_fixed(a: &[f64], _b: &[f64], _ix: &[usize], z: &mut [f64], _n: usize) -> u64 {
    for i in 0..8192 {
        let x = a[i];
        let q = x / 7.0f64;
        z[i] = q.sqrt();
    }
    0
}

#[inline(never)]
fn stencil_scan_f32_2d_fixed(
    a: &[f32],
    _b: &[f32],
    _ix: &[usize],
    z: &mut [f32],
    _n: usize,
) -> u64 {
    for row in 0..8192 / 64 {
        for col in 0..64 {
            let i = row * 64 + col;
            let x = a[col * (8192 / 64) + row];
            z[i] = if row == 0 || col == 0 {
                x
            } else {
                (z[i - 1] + z[i - 64]) / 2.0
            };
        }
    }
    0
}

#[inline(never)]
fn sub_map_f32_fixed(a: &[f32], b: &[f32], _ix: &[usize], z: &mut [f32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x: f32 = a[i];
        let y: f32 = b[i];
        z[i] = x - y;
    }
    0
}

#[inline(never)]
fn swap_map_u16_fixed(a: &[u16], _b: &[u16], _ix: &[usize], z: &mut [u16], _n: usize) -> u64 {
    for i in 0..8192 {
        let x = a[i];
        z[i] = x.swap_bytes();
    }
    0
}

#[inline(never)]
fn swap_map_u16_runtime(a: &[u16], _b: &[u16], _ix: &[usize], z: &mut [u16], n: usize) -> u64 {
    for i in 0..n {
        let x = a[i];
        z[i] = x.swap_bytes();
    }
    0
}

#[inline(never)]
fn swap_map_u32_fixed(a: &[u32], _b: &[u32], _ix: &[usize], z: &mut [u32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x = a[i];
        z[i] = x.swap_bytes();
    }
    0
}

#[inline(never)]
fn swap_map_u64_fixed(a: &[u64], _b: &[u64], _ix: &[usize], z: &mut [u64], _n: usize) -> u64 {
    for i in 0..8192 {
        let x = a[i];
        z[i] = x.swap_bytes();
    }
    0
}

#[inline(never)]
fn trunc_map_f32_fixed(a: &[f32], _b: &[f32], _ix: &[usize], z: &mut [f32], _n: usize) -> u64 {
    for i in 0..8192 {
        let x = a[i];
        let q = x / 7.0f32;
        z[i] = q.trunc();
    }
    0
}

#[inline(never)]
fn trunc_map_f64_fixed(a: &[f64], _b: &[f64], _ix: &[usize], z: &mut [f64], _n: usize) -> u64 {
    for i in 0..8192 {
        let x = a[i];
        let q = x / 7.0f64;
        z[i] = q.trunc();
    }
    0
}

#[inline(never)]
fn zigzag_fold_i32_conditional_runtime(
    a: &[i32],
    _b: &[i32],
    _ix: &[usize],
    _z: &mut [i32],
    n: usize,
) -> u64 {
    let mut v = a[0];
    for _ in 0..n {
        v += if v > 10 { -5 } else { 7 };
    }
    bits_i32(v)
}
fn main() {
    let args: Vec<_> = std::env::args().collect();
    if args.len() < 2 {
        std::process::exit(2)
    }
    if args[1] == "list" {
        print!(
            "find_index_u32_u64_early_data\t5601\n\
add_map_u32_fixed\t15453\n\
add_map_u32_runtime\t15071\n\
find_index_u8_u64_early_data\t5549\n\
add_fold_u32_runtime\t67817\n\
copy_map_u32_runtime\t20345\n\
copy_map_u32_fixed\t20691\n\
add_fold_u32_fixed\t46951\n\
add_map_f32_fixed\t8719\n\
add_fold_f32_fixed\t3053\n\
find_index_u32_u64_sentinel_data\t15853\n\
find_index_u16_u64_early_data\t6043\n\
madd_fold_u8_u32_fixed\t5151\n\
add_map_u8_fixed\t122071\n\
select_fold_u32_conditional_runtime\t4003\n\
add_fold_f32_runtime\t2993\n\
madd_fold_u8_u32_runtime\t4807\n\
madd_map_f32_fixed\t13269\n\
add_map_u32_batch\t4167\n\
find_index_f32_u64_early_data\t3791\n\
add_map_u8_runtime\t93901\n\
select_fold_u64_conditional_runtime\t3815\n\
select_fold_u32_conditional_fixed\t3963\n\
find_index_u8_u64_sentinel_data\t58129\n\
add_fold_f64_fixed\t2957\n\
madd_map_f32_batch\t2571\n\
add_map_f64_fixed\t7443\n\
copy_map_u8_runtime\t122071\n\
madd_fold_f32_fixed\t2853\n\
madd_map_f64_batch\t2491\n\
copy_map_u8_fixed\t81381\n\
mul_map_f32_fixed\t8085\n\
add_map_u64_fixed\t7181\n\
select_fold_f32_conditional_runtime\t2211\n\
add_fold_u64_runtime\t21417\n\
madd_map_f64_fixed\t6261\n\
add_map_u32_stride2_fixed\t3779\n\
add_map_f32_batch\t2839\n\
add_map_u16_fixed\t50863\n\
mul_map_f32_runtime\t15259\n\
add_map_u32_conditional_fixed\t591\n\
find_index_u64_early_data\t4003\n\
max_fold_f32_conditional_runtime\t1501\n\
add_map_u32_conditional_runtime\t719\n\
madd_map_f32_conditional_fixed\t841\n\
add_map_u32_overlap_fixed\t2375\n\
add_map_f64_batch\t3449\n\
max_fold_u32_conditional_runtime\t1989\n\
copy_map_u64_fixed\t10259\n\
copy_map_u64_runtime\t10433\n\
add_fold_f64_runtime\t3053\n\
madd_map_f64_2d_fixed\t1663\n\
find_index_f64_u64_early_data\t3803\n\
add_map_u32_early_runtime\t3509\n\
copy_map_u32_conditional_runtime\t631\n\
madd_map_u32_fixed\t14195\n\
add_map_f32_overlap_fixed\t1443\n\
madd_fold_f32_runtime\t2873\n\
madd_fold_f64_fixed\t2913\n\
madd_map_f64_runtime\t6293\n\
copy_map_u32_batch\t7181\n\
madd_map_u32_batch\t3373\n\
madd_map_u32_runtime\t14533\n\
select_map_u32_conditional_runtime\t3419\n\
add_map_f32_runtime\t15651\n\
add_map_f64_runtime\t7927\n\
mul_map_f64_batch\t3549\n\
mul_map_f64_fixed\t8085\n\
madd_fold_u32_fixed\t4505\n\
max_fold_u32_conditional_fixed\t1957\n\
select_map_u32_conditional_fixed\t2985\n\
add_map_u64_runtime\t7629\n\
madd_map_f32_runtime\t12987\n\
madd_fold_f64_runtime\t2977\n\
madd_fold_u16_u32_runtime\t4825\n\
copy_map_u32_conditional_fixed\t1263\n\
min_fold_u32_conditional_runtime\t2957\n\
madd_fold_f64_2d_fixed\t2181\n\
mul_map_f64_runtime\t8085\n\
madd_fold_u16_u32_fixed\t4845\n\
add_map_u32_reverse_fixed\t2999\n\
mul_map_u32_batch\t5109\n\
mul_map_u32_runtime\t16497\n\
add_map_u64_batch\t4391\n\
min_fold_u64_conditional_runtime\t2977\n\
add_map_u8_u32_fixed\t5601\n\
copy_map_u8_batch\t11851\n\
add_fold_f32_2d_fixed\t2963\n\
madd_map_f32_overlap_fixed\t1097\n\
max_fold_f32_conditional_fixed\t1533\n\
min_fold_f32_conditional_runtime\t1547\n\
copy_map_f64_batch\t7979\n\
copy_map_u32_overlap_fixed\t46951\n\
copy_map_f32_batch\t8193\n\
add_fold_u16_u32_fixed\t6013\n\
add_map_u32_2d_fixed\t2367\n\
add_map_u32_overlap_runtime\t2423\n\
copy_map_u32_2d_runtime\t4055\n\
copy_map_u32_reverse_fixed\t4983\n\
min_fold_u32_conditional_fixed\t2985\n\
shl_map_u32_fixed\t17439\n\
add_map_u64_stride2_fixed\t4195\n\
find_index_u64_sentinel_data\t7727\n\
add_map_f32_2d_fixed\t1661\n\
madd_scan_f32_fixed\t3023\n\
copy_map_u16_fixed\t87193\n\
add_map_u32_scatter_runtime\t2559\n\
add_map_u32_stride4_fixed\t4015\n\
add_map_u64_early_runtime\t3913\n\
add_fold_u64_fixed\t23475\n\
max_fold_u64_conditional_runtime\t2025\n\
add_fold_u8_u32_fixed\t122071\n\
select_map_u8_conditional_fixed\t3075\n\
copy_map_f32_runtime\t19377\n\
mul_map_f32_batch\t3015\n\
add_fold_f64_2d_fixed\t3053\n\
copy_map_f64_runtime\t10007\n\
add_map_u16_early_fixed\t4097\n\
madd_fold_u16_u64_runtime\t4883\n\
add_fold_u32_stride4_fixed\t6073\n\
copy_map_u32_gather_runtime\t4845\n\
copy_map_u32_overlap_runtime\t45211\n\
madd_fold_u32_2d_fixed\t2309\n\
madd_fold_u32_runtime\t4659\n\
select_map_u32_conditional_batch\t3355\n\
sub_map_u32_batch\t4963\n\
select_fold_u64_reverse_conditional_fixed\t2941\n\
add_fold_u8_u32_runtime\t122071\n\
madd_map_u8_runtime\t53075\n\
max_map_f32_conditional_fixed\t17193\n\
min_fold_f32_conditional_fixed\t1493\n\
mul_fold_f32_fixed\t1493\n\
select_fold_f32_conditional_fixed\t2233\n\
copy_map_f64_fixed\t9391\n\
add_map_u16_early_runtime\t3851\n\
add_map_u32_stride2_runtime\t4003\n\
add_scan_u32_runtime\t5525\n\
copy_map_u32_2d_fixed\t3667\n\
copy_map_u32_stride2_fixed\t5927\n\
copy_map_u32_stride4_fixed\t3951\n\
udiv_map_u32_batch\t981\n\
add_map_u32_u8_fixed\t5575\n\
select_fold_u64_conditional_fixed\t4111\n\
select_fold_u8_u32_conditional_runtime\t4083\n\
lshr_map_u8_fixed\t122071\n\
add_scan_f32_fixed\t3083\n\
copy_map_f32_gather_fixed\t5239\n\
add_fold_u16_runtime\t93901\n\
add_map_u16_batch\t6975\n\
add_map_u16_u8_fixed\t6293\n\
add_fold_u32_reverse_fixed\t5087\n\
add_fold_u32_early_runtime\t4903\n\
copy_map_u32_stride2_runtime\t7181\n\
copy_map_u32_early_fixed\t4209\n\
mul_fold_u32_runtime\t2127\n\
mul_map_u32_fixed\t17691\n\
xor_fold_u32_runtime\t67817\n\
add_fold_u32_u64_runtime\t6325\n\
select_fold_u64_u32_conditional_runtime\t4225\n\
copy_map_u64_stride2_fixed\t6165\n\
madd_fold_u8_u64_runtime\t5217\n\
copy_map_f32_gather_runtime\t5263\n\
copy_map_f32_conditional_fixed\t721\n\
madd_map_f32_2d_fixed\t1455\n\
mul_fold_f32_runtime\t1595\n\
sub_map_f32_batch\t3197\n\
add_map_f64_2d_fixed\t2011\n\
add_map_f64_stride2_fixed\t3131\n\
add_map_u16_runtime\t61035\n\
shl_map_u16_batch\t10007\n\
find_index_u16_u64_sentinel_data\t32125\n\
add_fold_u32_conditional_runtime\t3171\n\
and_map_u32_fixed\t16955\n\
copy_map_u32_gather_fixed\t5109\n\
min_map_u32_conditional_runtime\t4539\n\
shl_map_u32_runtime\t18497\n\
mul_map_u64_fixed\t4641\n\
select_map_u64_conditional_batch\t3479\n\
add_map_u64_u8_fixed\t4361\n\
add_fold_u8_u16_fixed\t3107\n\
add_map_u8_u16_fixed\t6135\n\
add_map_u8_u64_fixed\t5705\n\
add_map_u8_stride2_fixed\t5003\n\
mul_map_u8_runtime\t55487\n\
div_map_f64_runtime\t3099\n\
add_map_u64_stride3_fixed\t4521\n\
sign_map_i8_i32_runtime\t9249\n\
zero_map_u8_u32_fixed\t7677\n\
div_map_f32_batch\t1859\n\
sign_map_i16_i32_runtime\t6745\n\
narrow_map_u16_u8_fixed\t7017\n\
narrow_map_u32_u16_batch\t8657\n\
narrow_map_u32_u16_fixed\t6975\n\
zero_map_u8_u16_fixed\t6821\n\
zero_map_u8_u32_runtime\t7267\n\
zero_map_u8_u64_fixed\t6165\n\
abs_map_f64_2d_runtime\t1999\n\
abs_map_i8_runtime\t3851\n\
add_fold_f32_stride2_runtime\t2935\n\
add_fold_f32_stride4_conditional_runtime\t647\n\
add_fold_f32_stride4_fixed\t3123\n\
add_fold_f64_conditional_runtime\t627\n\
add_fold_f64_reverse_runtime\t3213\n\
add_fold_f64_stride4_fixed\t3229\n\
add_fold_u16_fixed\t93901\n\
add_fold_u16_stride4_runtime\t3221\n\
add_fold_u32_2d_fixed\t4361\n\
add_fold_u32_conditional_fixed\t3213\n\
add_fold_u32_gather_conditional_fixed\t3171\n\
add_fold_u32_gather_fixed\t5869\n\
add_fold_u32_stride2_fixed\t6391\n\
add_fold_u32_stride2_runtime\t6425\n\
add_fold_u32_stride3_fixed\t6425\n\
add_fold_u32_u64_fixed\t6459\n\
add_fold_u32_u8_gather_runtime\t3107\n\
add_fold_u64_gather_fixed\t4345\n\
add_fold_u64_reverse_fixed\t4659\n\
add_fold_u64_u32_2d_fixed\t5087\n\
add_fold_u64_u32_runtime\t5841\n\
add_fold_u8_fixed\t152589\n\
add_fold_u8_runtime\t152589\n\
add_fold_u8_u32_conditional_fixed\t2845\n\
add_fold_u8_u64_fixed\t122071\n\
add_map_f32_2d_runtime\t2009\n\
add_map_f32_conditional_fixed\t917\n\
add_map_f32_early_batch\t1939\n\
add_map_f32_early_runtime\t1929\n\
add_map_f32_overlap_runtime\t1481\n\
add_map_f32_reverse_fixed\t2299\n\
add_map_f32_scatter_fixed\t2287\n\
add_map_f64_conditional_fixed\t771\n\
add_map_f64_conditional_runtime\t869\n\
add_map_f64_f32_batch\t2793\n\
add_map_f64_stride3_runtime\t2971\n\
add_map_f64_stride4_fixed\t2039\n\
add_map_f64_stride4_runtime\t2035\n\
add_map_u16_2d_conditional_fixed\t889\n\
add_map_u16_2d_fixed\t2417\n\
add_map_u16_overlap_fixed\t2381\n\
add_map_u16_stride2_fixed\t4751\n\
add_map_u16_stride3_fixed\t4787\n\
add_map_u16_stride4_fixed\t4883\n\
add_map_u16_u32_batch\t5841\n\
add_map_u16_u32_fixed\t5625\n\
add_map_u32_2d_runtime\t2389\n\
add_map_u32_early_fixed\t3977\n\
add_map_u32_gather_conditional_fixed\t693\n\
add_map_u32_gather_conditional_runtime\t719\n\
add_map_u32_gather_fixed\t3519\n\
add_map_u32_gather_runtime\t3419\n\
add_map_u32_stride2_conditional_fixed\t931\n\
add_map_u32_stride4_conditional_runtime\t735\n\
add_map_u32_stride4_runtime\t3951\n\
add_map_u32_u16_batch\t5307\n\
add_map_u32_u16_runtime\t5173\n\
add_map_u32_u64_gather_fixed\t3317\n\
add_map_u32_u64_runtime\t4731\n\
add_map_u32_u8_2d_fixed\t2357\n\
add_map_u32_u8_stride2_fixed\t4329\n\
add_map_u64_gather_runtime\t2539\n\
add_map_u64_stride4_runtime\t3791\n\
add_map_u64_u8_runtime\t4181\n\
add_map_u8_2d_fixed\t2381\n\
add_map_u8_2d_runtime\t2403\n\
add_map_u8_batch\t6599\n\
add_map_u8_early_runtime\t4455\n\
add_map_u8_overlap_fixed\t3689\n\
add_map_u8_overlap_runtime\t3723\n\
add_map_u8_stride2_runtime\t4845\n\
add_map_u8_stride4_runtime\t5813\n\
add_map_u8_u32_2d_fixed\t2423\n\
add_map_u8_u32_stride2_fixed\t4863\n\
add_map_u8_u64_runtime\t5601\n\
and_fold_u32_fixed\t64249\n\
and_fold_u32_stride4_fixed\t5927\n\
and_fold_u64_u32_stride3_fixed\t5927\n\
and_map_u32_batch\t4625\n\
and_map_u32_early_runtime\t4625\n\
and_map_u32_overlap_runtime\t2331\n\
and_map_u32_runtime\t15651\n\
and_map_u8_fixed\t122071\n\
and_map_u8_runtime\t122071\n\
and_map_u8_u64_2d_fixed\t2343\n\
ashr_map_i16_fixed\t93901\n\
ashr_map_i16_i8_conditional_runtime\t2853\n\
ashr_map_i16_stride4_fixed\t5785\n\
ashr_map_i32_batch\t6671\n\
ashr_map_i32_i64_fixed\t5841\n\
ashr_map_i32_scatter_runtime\t2957\n\
avg_map_u16_conditional_fixed\t621\n\
avg_map_u32_fixed\t3053\n\
avg_map_u32_gather_runtime\t2957\n\
avg_map_u32_runtime\t2977\n\
avg_map_u32_u64_batch\t3623\n\
avg_map_u8_batch\t3273\n\
avg_map_u8_fixed\t2971\n\
avg_map_u8_overlap_conditional_fixed\t695\n\
avg_map_u8_runtime\t2971\n\
avg_map_u8_u16_fixed\t3469\n\
avg_map_u8_u32_fixed\t2977\n\
copy_map_f32_fixed\t17953\n\
copy_map_f32_overlap_fixed\t45211\n\
copy_map_f32_reverse_fixed\t5045\n\
copy_map_f32_scatter_fixed\t3265\n\
copy_map_f64_stride2_fixed\t5955\n\
copy_map_f64_stride4_runtime\t3901\n\
copy_map_u16_2d_fixed\t2893\n\
copy_map_u16_batch\t11739\n\
copy_map_u16_early_batch\t5173\n\
copy_map_u16_gather_fixed\t4883\n\
copy_map_u16_reverse_runtime\t4983\n\
copy_map_u16_runtime\t87193\n\
copy_map_u16_stride2_conditional_runtime\t1329\n\
copy_map_u16_stride4_fixed\t6105\n\
copy_map_u32_early_batch\t4677\n\
copy_map_u32_early_runtime\t4455\n\
copy_map_u32_gather_conditional_fixed\t661\n\
copy_map_u32_stride4_conditional_fixed\t587\n\
copy_map_u32_stride4_runtime\t3951\n\
copy_map_u64_2d_fixed\t2957\n\
copy_map_u64_batch\t7535\n\
copy_map_u64_early_fixed\t4029\n\
copy_map_u64_gather_conditional_fixed\t755\n\
copy_map_u64_gather_conditional_runtime\t723\n\
copy_map_u64_stride3_fixed\t5785\n\
copy_map_u8_2d_fixed\t2887\n\
copy_map_u8_conditional_fixed\t901\n\
copy_map_u8_gather_fixed\t4825\n\
copy_map_u8_overlap_fixed\t87193\n\
copy_map_u8_overlap_runtime\t87193\n\
copy_map_u8_reverse_fixed\t4845\n\
copy_map_u8_stride3_runtime\t5955\n\
ctpop_map_u64_u32_stride4_fixed\t3963\n\
ctpop_map_u8_fixed\t5869\n\
div_map_f32_fixed\t9537\n\
div_map_f64_batch\t1467\n\
div_map_f64_fixed\t2957\n\
fill_map_f32_batch\t11739\n\
fill_map_f32_fixed\t76295\n\
fill_map_f32_reverse_fixed\t6635\n\
fill_map_f64_2d_fixed\t753\n\
fill_map_f64_2d_runtime\t753\n\
fill_map_f64_batch\t8249\n\
fill_map_f64_fixed\t6529\n\
fill_map_f64_stride2_runtime\t5869\n\
fill_map_u16_2d_fixed\t4361\n\
fill_map_u16_batch\t12087\n\
fill_map_u16_fixed\t87193\n\
fill_map_u16_reverse_fixed\t6783\n\
fill_map_u16_stride4_fixed\t7825\n\
fill_map_u32_2d_fixed\t4111\n\
fill_map_u32_batch\t12087\n\
fill_map_u32_conditional_fixed\t625\n\
fill_map_u32_fixed\t46951\n\
fill_map_u32_runtime\t71807\n\
fill_map_u32_scatter_fixed\t76295\n\
fill_map_u32_stride2_fixed\t8031\n\
fill_map_u64_2d_conditional_fixed\t723\n\
fill_map_u64_batch\t7927\n\
fill_map_u64_fixed\t7825\n\
fill_map_u64_stride4_fixed\t2941\n\
fill_map_u8_conditional_fixed\t1261\n\
fill_map_u8_conditional_runtime\t1619\n\
fill_map_u8_fixed\t174387\n\
fill_map_u8_runtime\t152589\n\
fill_map_u8_stride2_fixed\t8977\n\
fill_map_u8_stride4_fixed\t11969\n\
find_index_f64_u64_sentinel_data\t3499\n\
iota_map_f32_2d_fixed\t1991\n\
iota_map_f32_2d_runtime\t2011\n\
iota_map_f32_batch\t2873\n\
iota_map_f32_fixed\t2879\n\
iota_map_f32_runtime\t2893\n\
iota_map_f32_stride2_fixed\t2867\n\
iota_map_f64_batch\t3645\n\
iota_map_f64_fixed\t3029\n\
iota_map_u16_fixed\t6493\n\
iota_map_u16_stride2_fixed\t5985\n\
iota_map_u32_2d_runtime\t3699\n\
iota_map_u32_batch\t7267\n\
iota_map_u32_conditional_fixed\t761\n\
iota_map_u32_fixed\t6043\n\
iota_map_u32_runtime\t6043\n\
iota_map_u32_stride2_fixed\t5927\n\
iota_map_u32_stride4_runtime\t3989\n\
iota_map_u64_fixed\t6671\n\
iota_map_u64_reverse_fixed\t4329\n\
iota_map_u64_runtime\t6635\n\
iota_map_u8_fixed\t6745\n\
iota_map_u8_runtime\t5841\n\
iota_map_u8_stride2_fixed\t5897\n\
iota_map_u8_stride2_runtime\t5897\n\
lshr_map_u16_fixed\t76295\n\
lshr_map_u32_fixed\t17439\n\
lshr_map_u32_u16_conditional_fixed\t451\n\
lshr_map_u32_u8_stride4_runtime\t2807\n\
madd_fold_f32_conditional_runtime\t1061\n\
madd_fold_f32_f64_runtime\t2625\n\
madd_fold_f32_gather_fixed\t2935\n\
madd_fold_f32_gather_runtime\t2963\n\
madd_fold_f32_stride4_fixed\t2971\n\
madd_fold_f64_conditional_runtime\t891\n\
madd_fold_f64_gather_runtime\t2321\n\
madd_fold_f64_reverse_fixed\t2963\n\
madd_fold_f64_stride2_runtime\t2957\n\
madd_fold_f64_stride4_fixed\t2949\n\
madd_fold_u16_fixed\t2719\n\
madd_fold_u16_u32_2d_fixed\t2343\n\
madd_fold_u16_u32_stride2_runtime\t4225\n\
madd_fold_u16_u32_stride3_runtime\t2963\n\
madd_fold_u16_u64_conditional_fixed\t987\n\
madd_fold_u32_conditional_fixed\t675\n\
madd_fold_u32_conditional_runtime\t1101\n\
madd_fold_u32_gather_runtime\t3015\n\
madd_fold_u32_stride3_runtime\t2971\n\
madd_fold_u32_stride4_fixed\t3769\n\
madd_fold_u32_u64_conditional_fixed\t955\n\
madd_fold_u32_u64_fixed\t5813\n\
madd_fold_u32_u64_runtime\t5731\n\
madd_map_f32_conditional_runtime\t1373\n\
madd_map_f32_early_fixed\t2011\n\
madd_map_f32_early_runtime\t1969\n\
madd_map_f32_gather_conditional_fixed\t539\n\
madd_map_f32_gather_fixed\t2299\n\
madd_map_f32_gather_runtime\t2295\n\
madd_map_f32_overlap_conditional_fixed\t941\n\
madd_map_f32_overlap_runtime\t1079\n\
madd_map_f32_reverse_fixed\t2299\n\
madd_map_f32_reverse_runtime\t2299\n\
madd_map_f32_scatter_fixed\t2215\n\
madd_map_f32_stride2_fixed\t2671\n\
madd_map_f32_stride2_runtime\t2907\n\
madd_map_f32_stride4_runtime\t1879\n\
madd_map_f64_conditional_fixed\t567\n\
madd_map_f64_early_batch\t2219\n\
madd_map_f64_overlap_fixed\t1233\n\
madd_map_f64_scatter_runtime\t1349\n\
madd_map_u16_batch\t5239\n\
madd_map_u16_conditional_fixed\t1039\n\
madd_map_u16_overlap_conditional_runtime\t657\n\
madd_map_u16_runtime\t55487\n\
madd_map_u16_stride2_fixed\t3107\n\
madd_map_u32_conditional_fixed\t1055\n\
madd_map_u32_overlap_fixed\t1735\n\
madd_map_u32_overlap_runtime\t1729\n\
madd_map_u32_stride2_fixed\t3053\n\
madd_map_u32_stride2_runtime\t2963\n\
madd_map_u32_stride3_fixed\t3229\n\
madd_map_u32_stride4_fixed\t3099\n\
madd_map_u32_u64_runtime\t3391\n\
madd_map_u64_batch\t3711\n\
madd_map_u64_fixed\t3265\n\
madd_map_u8_fixed\t53075\n\
madd_map_u8_stride4_runtime\t3655\n\
madd_map_u8_u64_fixed\t3429\n\
madd_map_u8_u64_runtime\t3411\n\
max_fold_f32_f64_conditional_fixed\t1489\n\
max_fold_f64_conditional_fixed\t1501\n\
max_fold_f64_conditional_runtime\t1503\n\
max_fold_f64_stride2_conditional_runtime\t1501\n\
max_fold_u16_conditional_fixed\t1989\n\
max_fold_u32_2d_conditional_fixed\t1983\n\
max_fold_u32_stride2_conditional_runtime\t1947\n\
max_fold_u8_conditional_fixed\t1963\n\
max_map_f32_stride2_conditional_runtime\t2971\n\
max_map_f64_conditional_fixed\t8361\n\
max_map_u32_conditional_fixed\t3075\n\
min_fold_f64_conditional_runtime\t1491\n\
min_fold_f64_stride2_conditional_runtime\t1505\n\
min_fold_u16_u32_conditional_fixed\t2971\n\
min_fold_u64_u32_conditional_runtime\t2977\n\
min_fold_u8_u32_conditional_runtime\t2993\n\
min_map_f32_overlap_conditional_runtime\t2927\n\
min_map_u16_conditional_fixed\t4407\n\
min_map_u32_overlap_conditional_runtime\t2935\n\
mul_fold_f32_conditional_fixed\t3839\n\
mul_fold_u32_2d_fixed\t2009\n\
mul_fold_u32_conditional_fixed\t929\n\
mul_fold_u8_fixed\t1497\n\
mul_map_f32_conditional_fixed\t931\n\
mul_map_f32_early_runtime\t1899\n\
mul_map_f32_overlap_fixed\t1423\n\
mul_map_f32_reverse_runtime\t2229\n\
mul_map_f32_stride2_fixed\t2907\n\
mul_map_f64_2d_fixed\t1811\n\
mul_map_f64_2d_runtime\t2059\n\
mul_map_f64_stride4_runtime\t2031\n\
mul_map_u16_fixed\t76295\n\
mul_map_u16_u32_batch\t5785\n\
mul_map_u16_u32_runtime\t5679\n\
mul_map_u16_u32_stride2_runtime\t4883\n\
mul_map_u32_conditional_runtime\t1601\n\
mul_map_u32_early_runtime\t4313\n\
mul_map_u32_overlap_conditional_runtime\t457\n\
mul_map_u32_overlap_runtime\t2467\n\
mul_map_u64_stride2_runtime\t4555\n\
mul_map_u8_fixed\t55487\n\
mul_map_u8_overlap_runtime\t3851\n\
mul_map_u8_u16_fixed\t6043\n\
mul_map_u8_u16_runtime\t6293\n\
mul_map_u8_u16_stride2_runtime\t5379\n\
mul_map_u8_u32_fixed\t6261\n\
mul_map_u8_u32_runtime\t6261\n\
mul_map_u8_u32_stride2_fixed\t5087\n\
narrow_map_u16_u8_batch\t12585\n\
narrow_map_u16_u8_conditional_runtime\t963\n\
narrow_map_u32_u16_2d_fixed\t3827\n\
narrow_map_u32_u16_2d_runtime\t3581\n\
narrow_map_u32_u16_conditional_runtime\t1357\n\
narrow_map_u32_u16_early_runtime\t4283\n\
narrow_map_u32_u16_runtime\t6359\n\
narrow_map_u32_u16_stride2_fixed\t6821\n\
narrow_map_u32_u8_2d_runtime\t4043\n\
narrow_map_u32_u8_batch\t10007\n\
narrow_map_u32_u8_fixed\t7097\n\
narrow_map_u32_u8_runtime\t6229\n\
narrow_map_u32_u8_stride4_fixed\t4111\n\
narrow_map_u64_u32_scatter_runtime\t2757\n\
narrow_map_u64_u8_runtime\t7629\n\
or_fold_u16_u32_fixed\t6325\n\
or_fold_u32_2d_fixed\t4269\n\
or_fold_u32_fixed\t64249\n\
or_fold_u32_reverse_fixed\t5023\n\
or_fold_u8_fixed\t174387\n\
or_fold_u8_u32_runtime\t6197\n\
or_map_u32_batch\t4787\n\
or_map_u32_conditional_runtime\t1673\n\
or_map_u32_early_runtime\t4083\n\
or_map_u32_fixed\t16063\n\
or_map_u32_runtime\t16277\n\
or_map_u64_fixed\t8305\n\
or_map_u64_runtime\t8361\n\
or_map_u8_2d_fixed\t2487\n\
or_map_u8_batch\t7877\n\
or_map_u8_fixed\t122071\n\
or_map_u8_u16_fixed\t6293\n\
or_map_u8_u32_fixed\t6197\n\
select_fold_f64_conditional_fixed\t2441\n\
select_fold_f64_conditional_runtime\t2447\n\
select_fold_u32_2d_conditional_fixed\t2985\n\
select_fold_u32_reverse_conditional_fixed\t2853\n\
select_fold_u32_u64_conditional_fixed\t3827\n\
select_fold_u32_u8_conditional_runtime\t3791\n\
select_fold_u8_conditional_fixed\t3711\n\
select_fold_u8_conditional_runtime\t3791\n\
select_fold_u8_u32_conditional_fixed\t3875\n\
select_map_f32_conditional_fixed\t2245\n\
select_map_f64_conditional_batch\t2021\n\
select_map_f64_conditional_fixed\t2249\n\
select_map_f64_conditional_runtime\t2249\n\
select_map_f64_stride2_conditional_fixed\t2253\n\
select_map_u16_2d_conditional_fixed\t1935\n\
select_map_u16_u32_conditional_fixed\t3863\n\
select_map_u16_u8_conditional_runtime\t3053\n\
select_map_u32_stride4_conditional_fixed\t2119\n\
select_map_u32_u16_conditional_fixed\t3951\n\
select_map_u32_u16_conditional_runtime\t3951\n\
select_map_u32_u8_conditional_fixed\t3015\n\
select_map_u64_2d_conditional_fixed\t1621\n\
select_map_u64_u8_conditional_runtime\t3045\n\
select_map_u8_conditional_runtime\t3439\n\
shl_map_u16_fixed\t76295\n\
shl_map_u16_stride4_fixed\t6013\n\
shl_map_u16_u32_fixed\t6043\n\
shl_map_u16_u8_runtime\t6043\n\
shl_map_u32_2d_fixed\t2309\n\
shl_map_u32_stride2_fixed\t6013\n\
shl_map_u32_stride4_fixed\t2845\n\
shl_map_u32_u64_fixed\t6013\n\
shl_map_u64_fixed\t9111\n\
shl_map_u8_fixed\t122071\n\
shl_map_u8_u32_fixed\t6043\n\
sign_map_i16_i32_fixed\t8139\n\
sign_map_i8_i16_fixed\t7399\n\
sign_map_i8_i16_runtime\t6599\n\
sign_map_i8_i16_stride3_conditional_fixed\t3411\n\
sign_map_i8_i32_stride2_fixed\t5869\n\
sign_map_i8_i32_stride2_runtime\t6043\n\
sign_map_i8_i64_runtime\t8305\n\
sub_fold_f32_fixed\t2819\n\
sub_fold_f64_fixed\t2839\n\
sub_fold_u16_fixed\t2867\n\
sub_fold_u16_u32_2d_fixed\t3901\n\
sub_fold_u16_u32_stride4_fixed\t5897\n\
sub_fold_u32_2d_fixed\t4055\n\
sub_fold_u32_conditional_runtime\t2985\n\
sub_fold_u32_early_runtime\t4097\n\
sub_fold_u32_fixed\t5759\n\
sub_fold_u32_runtime\t5955\n\
sub_fold_u32_stride2_runtime\t5927\n\
sub_fold_u32_stride4_runtime\t5955\n\
sub_fold_u64_2d_fixed\t4539\n\
sub_fold_u8_fixed\t2949\n\
sub_fold_u8_u32_fixed\t5955\n\
sub_map_f32_overlap_fixed\t1469\n\
sub_map_f32_stride2_fixed\t2957\n\
sub_map_f64_batch\t3601\n\
sub_map_f64_stride2_fixed\t2949\n\
sub_map_u16_2d_fixed\t2403\n\
sub_map_u16_early_runtime\t3977\n\
sub_map_u16_u8_fixed\t5869\n\
sub_map_u32_2d_fixed\t2299\n\
sub_map_u32_early_runtime\t3519\n\
sub_map_u32_fixed\t14031\n\
sub_map_u32_overlap_conditional_fixed\t731\n\
sub_map_u32_overlap_fixed\t2427\n\
sub_map_u32_runtime\t15453\n\
sub_map_u32_stride3_fixed\t4439\n\
sub_map_u32_u16_fixed\t4083\n\
sub_map_u32_u8_fixed\t4069\n\
sub_map_u8_2d_fixed\t2339\n\
sub_map_u8_early_runtime\t3769\n\
sub_map_u8_u16_early_batch\t5307\n\
sub_map_u8_u16_fixed\t5731\n\
sub_scan_u32_stride2_fixed\t5897\n\
sub_scan_u32_u16_stride2_fixed\t5525\n\
udiv_map_u16_batch\t983\n\
xor_fold_u32_fixed\t64249\n\
xor_fold_u32_u8_stride2_fixed\t4903\n\
xor_map_u16_fixed\t58129\n\
xor_map_u32_batch\t4083\n\
xor_map_u32_early_runtime\t3581\n\
xor_map_u32_fixed\t15453\n\
xor_map_u8_fixed\t122071\n\
xor_map_u8_overlap_runtime\t3779\n\
xor_map_u8_u32_batch\t6043\n\
xor_map_u8_u32_fixed\t5841\n\
zero_map_u16_u32_fixed\t8031\n\
zero_map_u16_u32_runtime\t6073\n\
zero_map_u16_u32_stride4_fixed\t7583\n\
zero_map_u16_u64_stride2_fixed\t6073\n\
zero_map_u8_u16_runtime\t7629\n\
zero_map_u8_u32_batch\t9043\n\
zero_map_u8_u32_stride4_fixed\t6529\n\
add_fold_f32_batch\t2361\n\
allset_fold_u16_u8_runtime\t2197\n\
allset_fold_u32_u8_runtime\t2265\n\
allset_fold_u64_u8_runtime\t1039\n\
allset_fold_u8_runtime\t1175\n\
avg_map_i8_conditional_fixed\t623\n\
avg_map_i8_fixed\t1269\n\
axpy_map_f32_fixed\t885\n\
biasavg_map_i8_fixed\t1785\n\
biasavg_map_u8_fixed\t2045\n\
broadcast_fold_f64_runtime\t2523\n\
broadcast_fold_u32_runtime\t34753\n\
cadd_map_f32_stride2_fixed\t649\n\
cadd_map_f64_stride2_fixed\t861\n\
ceil_map_f32_fixed\t1173\n\
ceil_map_f64_fixed\t1229\n\
ceilavg_map_i8_fixed\t1755\n\
ceilavg_map_u8_fixed\t1827\n\
ceilavg_map_u8_u16_conditional_fixed\t381\n\
cmla_map_f32_stride2_fixed\t421\n\
cmla_map_f64_stride2_fixed\t429\n\
cmls_map_f32_stride2_fixed\t471\n\
cmls_map_f64_stride2_fixed\t509\n\
cmul_map_f32_stride2_fixed\t629\n\
cmul_map_f64_stride2_fixed\t727\n\
convert_map_f32_f64_fixed\t1605\n\
convert_map_f32_i32_fixed\t1085\n\
convert_map_f64_f32_fixed\t1549\n\
convert_map_f64_i32_fixed\t1409\n\
convert_map_i16_f32_fixed\t1765\n\
convert_map_i32_f32_fixed\t1671\n\
convert_map_i32_f64_fixed\t1729\n\
convert_map_u16_f32_fixed\t1659\n\
convert_map_u32_f32_stride2_fixed\t1323\n\
convert_map_u8_f32_stride3_runtime\t1229\n\
ctpop_map_u32_batch\t2839\n\
ctz_map_u32_fixed\t2637\n\
ctz_map_u64_fixed\t2487\n\
doti16viai16_fold_i16_i32_runtime\t2451\n\
doti16viai32_fold_i16_i32_runtime\t2437\n\
doti32viai32_fold_i16_i32_runtime\t2461\n\
doti8viai16_fold_i8_i16_runtime\t2437\n\
doti8viai16_fold_i8_i32_fixed\t2427\n\
doti8viai16_fold_i8_i32_runtime\t2457\n\
doti8viai16_fold_i8_u32_fixed\t3963\n\
doti8viai16_fold_u8_i32_fixed\t2477\n\
doti8viai16_fold_u8_u32_fixed\t4239\n\
doti8viai32_fold_i8_i32_runtime\t2559\n\
doti8viau16_fold_i8_i32_fixed\t2575\n\
doti8viau16_fold_i8_u32_fixed\t3951\n\
doti8viau16_fold_u8_i32_fixed\t2539\n\
doti8viau16_fold_u8_u32_fixed\t4003\n\
dotu16viai32_fold_i8_u64_fixed\t4239\n\
dotu16viai64_fold_i8_u64_fixed\t4097\n\
dotu16viau16_fold_u16_u32_runtime\t3723\n\
dotu16viau32_fold_i8_u64_fixed\t5285\n\
dotu16viau32_fold_u16_u32_runtime\t4423\n\
dotu8viai16_fold_i8_i32_fixed\t2527\n\
dotu8viai16_fold_i8_u32_fixed\t4181\n\
dotu8viai16_fold_u8_i32_fixed\t2491\n\
dotu8viai16_fold_u8_u32_fixed\t3889\n\
dotu8viai32_fold_i8_u32_fixed\t4845\n\
dotu8viai64_fold_i16_u64_fixed\t4097\n\
dotu8viau16_fold_i8_i32_fixed\t2471\n\
dotu8viau16_fold_i8_u32_fixed\t3769\n\
dotu8viau16_fold_u8_i32_fixed\t2487\n\
dotu8viau16_fold_u8_u16_runtime\t2501\n\
dotu8viau16_fold_u8_u32_fixed\t4695\n\
dotu8viau16_fold_u8_u32_runtime\t4659\n\
dotu8viau32_fold_i8_u32_fixed\t5475\n\
doubling_fold_u64_runtime\t5575\n\
equal_map_u8_conditional_fixed\t1841\n\
even_map_f32_fixed\t1117\n\
even_map_f64_fixed\t1145\n\
field31_fold_u32_fixed\t2331\n\
field4_fold_u32_fixed\t2409\n\
field8_fold_u32_fixed\t3239\n\
field9_fold_u32_fixed\t2513\n\
floor_map_f32_fixed\t1107\n\
floor_map_f64_fixed\t1173\n\
halfdiff_map_i16_runtime\t1815\n\
halve_map_i32_fixed\t2045\n\
indices_fold_u32_2d_fixed\t18391\n\
indices_fold_u32_fixed\t35383\n\
indices_fold_u32_reverse_runtime\t20135\n\
indices_scan_u32_2d_fixed\t15235\n\
last_fold_f32_u64_conditional_fixed\t1735\n\
last_fold_f64_u64_conditional_fixed\t2005\n\
last_fold_u32_u64_conditional_fixed\t2523\n\
lceil_map_f64_i64_fixed\t807\n\
less_map_f32_conditional_runtime\t1643\n\
less_map_u32_conditional_batch\t1701\n\
less_map_u32_conditional_fixed\t1617\n\
less_map_u32_u8_conditional_fixed\t1681\n\
lfloor_map_f64_i64_fixed\t813\n\
madd_fold_f32_2d_fixed\t1029\n\
madd_fold_f32_batch\t2105\n\
madd_fold_i16_f32_runtime\t989\n\
max_fold_f32_2d_conditional_fixed\t1193\n\
maxabs_fold_f32_conditional_fixed\t1173\n\
maxabs_fold_f32_stride2_conditional_fixed\t1181\n\
msub_map_f32_2d_fixed\t755\n\
msub_map_f64_2d_fixed\t1479\n\
mul_map_u32_conditional_fixed\t535\n\
mulhi_map_u64_fixed\t1827\n\
neg_map_f64_fixed\t2887\n\
norm_fold_u16_u32_stride2_runtime\t1583\n\
parity_fold_u16_u8_runtime\t2145\n\
parity_fold_u32_u8_runtime\t2055\n\
parity_fold_u64_u8_runtime\t2233\n\
parity_fold_u8_runtime\t2219\n\
power_fold_u32_runtime\t1543\n\
ramp_map_f32_fixed\t1083\n\
rem_map_i32_fixed\t477\n\
remainder_fold_u32_runtime\t325\n\
rotadd_map_f32_stride2_fixed\t1241\n\
rotadd_map_f64_stride2_fixed\t1549\n\
rotadd_map_i16_stride2_fixed\t1803\n\
rotadd_map_i32_stride2_fixed\t1967\n\
rotadd_map_i64_stride2_fixed\t1689\n\
rotadd_map_i8_stride2_fixed\t2295\n\
rotadd_map_u16_stride2_fixed\t1969\n\
rotadd_map_u32_stride2_fixed\t1851\n\
rotadd_map_u64_stride2_fixed\t1679\n\
rotadd_map_u8_stride2_fixed\t2229\n\
round_map_f32_fixed\t1143\n\
round_map_f64_fixed\t1125\n\
rounded_fold_f32_f64_runtime\t2763\n\
sad_fold_u8_u32_runtime\t1919\n\
scale_fold_f32_fixed\t1211\n\
select_map_u64_conditional_fixed\t2879\n\
sincos_map_f32_fixed\t53\n\
sqrt_map_f64_fixed\t443\n\
stencil_scan_f32_2d_fixed\t361\n\
sub_map_f32_fixed\t7223\n\
swap_map_u16_fixed\t2621\n\
swap_map_u16_runtime\t2487\n\
swap_map_u32_fixed\t2615\n\
swap_map_u64_fixed\t2211\n\
trunc_map_f32_fixed\t1017\n\
trunc_map_f64_fixed\t1169\n\
zigzag_fold_i32_conditional_runtime\t1351\n\
"
        );
        return;
    }
    if args.len() != 3 {
        std::process::exit(2)
    }
    let Ok(rounds) = args[1].parse::<u64>() else {
        std::process::exit(2)
    };
    if rounds == 0 {
        std::process::exit(2)
    }
    let (ps, h) = match &args[2][..] {
        "find_index_u32_u64_early_data" => run(
            rounds,
            find_index_u32_u64_early_data,
            to_u32,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "add_map_u32_fixed" => run(
            rounds,
            add_map_u32_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "add_map_u32_runtime" => run(
            rounds,
            add_map_u32_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "find_index_u8_u64_early_data" => run(
            rounds,
            find_index_u8_u64_early_data,
            to_u8,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "add_fold_u32_runtime" => run(
            rounds,
            add_fold_u32_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "copy_map_u32_runtime" => run(
            rounds,
            copy_map_u32_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "copy_map_u32_fixed" => run(
            rounds,
            copy_map_u32_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "add_fold_u32_fixed" => run(
            rounds,
            add_fold_u32_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "add_map_f32_fixed" => run(
            rounds,
            add_map_f32_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "add_fold_f32_fixed" => run(
            rounds,
            add_fold_f32_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "find_index_u32_u64_sentinel_data" => run(
            rounds,
            find_index_u32_u64_sentinel_data,
            to_u32,
            to_u64,
            bits_u64,
            0,
            8192,
        ),
        "find_index_u16_u64_early_data" => run(
            rounds,
            find_index_u16_u64_early_data,
            to_u16,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "madd_fold_u8_u32_fixed" => run(
            rounds,
            madd_fold_u8_u32_fixed,
            to_u8,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "add_map_u8_fixed" => run(rounds, add_map_u8_fixed, to_u8, to_u8, bits_u8, 127, 8192),
        "select_fold_u32_conditional_runtime" => run(
            rounds,
            select_fold_u32_conditional_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "add_fold_f32_runtime" => run(
            rounds,
            add_fold_f32_runtime,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "madd_fold_u8_u32_runtime" => run(
            rounds,
            madd_fold_u8_u32_runtime,
            to_u8,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "madd_map_f32_fixed" => run(
            rounds,
            madd_map_f32_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "add_map_u32_batch" => run(
            rounds,
            add_map_u32_batch,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "find_index_f32_u64_early_data" => run(
            rounds,
            find_index_f32_u64_early_data,
            to_f32,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "add_map_u8_runtime" => run(rounds, add_map_u8_runtime, to_u8, to_u8, bits_u8, 127, 8192),
        "select_fold_u64_conditional_runtime" => run(
            rounds,
            select_fold_u64_conditional_runtime,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "select_fold_u32_conditional_fixed" => run(
            rounds,
            select_fold_u32_conditional_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "find_index_u8_u64_sentinel_data" => run(
            rounds,
            find_index_u8_u64_sentinel_data,
            to_u8,
            to_u64,
            bits_u64,
            0,
            8192,
        ),
        "add_fold_f64_fixed" => run(
            rounds,
            add_fold_f64_fixed,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "madd_map_f32_batch" => run(
            rounds,
            madd_map_f32_batch,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "add_map_f64_fixed" => run(
            rounds,
            add_map_f64_fixed,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "copy_map_u8_runtime" => run(
            rounds,
            copy_map_u8_runtime,
            to_u8,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "madd_fold_f32_fixed" => run(
            rounds,
            madd_fold_f32_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "madd_map_f64_batch" => run(
            rounds,
            madd_map_f64_batch,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "copy_map_u8_fixed" => run(rounds, copy_map_u8_fixed, to_u8, to_u8, bits_u8, 127, 8192),
        "mul_map_f32_fixed" => run(
            rounds,
            mul_map_f32_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "add_map_u64_fixed" => run(
            rounds,
            add_map_u64_fixed,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "select_fold_f32_conditional_runtime" => run(
            rounds,
            select_fold_f32_conditional_runtime,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "add_fold_u64_runtime" => run(
            rounds,
            add_fold_u64_runtime,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "madd_map_f64_fixed" => run(
            rounds,
            madd_map_f64_fixed,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "add_map_u32_stride2_fixed" => run(
            rounds,
            add_map_u32_stride2_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "add_map_f32_batch" => run(
            rounds,
            add_map_f32_batch,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "add_map_u16_fixed" => run(
            rounds,
            add_map_u16_fixed,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "mul_map_f32_runtime" => run(
            rounds,
            mul_map_f32_runtime,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "add_map_u32_conditional_fixed" => run(
            rounds,
            add_map_u32_conditional_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "find_index_u64_early_data" => run(
            rounds,
            find_index_u64_early_data,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "max_fold_f32_conditional_runtime" => run(
            rounds,
            max_fold_f32_conditional_runtime,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "add_map_u32_conditional_runtime" => run(
            rounds,
            add_map_u32_conditional_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "madd_map_f32_conditional_fixed" => run(
            rounds,
            madd_map_f32_conditional_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "add_map_u32_overlap_fixed" => run(
            rounds,
            add_map_u32_overlap_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "add_map_f64_batch" => run(
            rounds,
            add_map_f64_batch,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "max_fold_u32_conditional_runtime" => run(
            rounds,
            max_fold_u32_conditional_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "copy_map_u64_fixed" => run(
            rounds,
            copy_map_u64_fixed,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "copy_map_u64_runtime" => run(
            rounds,
            copy_map_u64_runtime,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "add_fold_f64_runtime" => run(
            rounds,
            add_fold_f64_runtime,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "madd_map_f64_2d_fixed" => run(
            rounds,
            madd_map_f64_2d_fixed,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "find_index_f64_u64_early_data" => run(
            rounds,
            find_index_f64_u64_early_data,
            to_f64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "add_map_u32_early_runtime" => run(
            rounds,
            add_map_u32_early_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "copy_map_u32_conditional_runtime" => run(
            rounds,
            copy_map_u32_conditional_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "madd_map_u32_fixed" => run(
            rounds,
            madd_map_u32_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "add_map_f32_overlap_fixed" => run(
            rounds,
            add_map_f32_overlap_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "madd_fold_f32_runtime" => run(
            rounds,
            madd_fold_f32_runtime,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "madd_fold_f64_fixed" => run(
            rounds,
            madd_fold_f64_fixed,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "madd_map_f64_runtime" => run(
            rounds,
            madd_map_f64_runtime,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "copy_map_u32_batch" => run(
            rounds,
            copy_map_u32_batch,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "madd_map_u32_batch" => run(
            rounds,
            madd_map_u32_batch,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "madd_map_u32_runtime" => run(
            rounds,
            madd_map_u32_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "select_map_u32_conditional_runtime" => run(
            rounds,
            select_map_u32_conditional_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "add_map_f32_runtime" => run(
            rounds,
            add_map_f32_runtime,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "add_map_f64_runtime" => run(
            rounds,
            add_map_f64_runtime,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "mul_map_f64_batch" => run(
            rounds,
            mul_map_f64_batch,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "mul_map_f64_fixed" => run(
            rounds,
            mul_map_f64_fixed,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "madd_fold_u32_fixed" => run(
            rounds,
            madd_fold_u32_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "max_fold_u32_conditional_fixed" => run(
            rounds,
            max_fold_u32_conditional_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "select_map_u32_conditional_fixed" => run(
            rounds,
            select_map_u32_conditional_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "add_map_u64_runtime" => run(
            rounds,
            add_map_u64_runtime,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "madd_map_f32_runtime" => run(
            rounds,
            madd_map_f32_runtime,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "madd_fold_f64_runtime" => run(
            rounds,
            madd_fold_f64_runtime,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "madd_fold_u16_u32_runtime" => run(
            rounds,
            madd_fold_u16_u32_runtime,
            to_u16,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "copy_map_u32_conditional_fixed" => run(
            rounds,
            copy_map_u32_conditional_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "min_fold_u32_conditional_runtime" => run(
            rounds,
            min_fold_u32_conditional_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "madd_fold_f64_2d_fixed" => run(
            rounds,
            madd_fold_f64_2d_fixed,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "mul_map_f64_runtime" => run(
            rounds,
            mul_map_f64_runtime,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "madd_fold_u16_u32_fixed" => run(
            rounds,
            madd_fold_u16_u32_fixed,
            to_u16,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "add_map_u32_reverse_fixed" => run(
            rounds,
            add_map_u32_reverse_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "mul_map_u32_batch" => run(
            rounds,
            mul_map_u32_batch,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "mul_map_u32_runtime" => run(
            rounds,
            mul_map_u32_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "add_map_u64_batch" => run(
            rounds,
            add_map_u64_batch,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "min_fold_u64_conditional_runtime" => run(
            rounds,
            min_fold_u64_conditional_runtime,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "add_map_u8_u32_fixed" => run(
            rounds,
            add_map_u8_u32_fixed,
            to_u8,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "copy_map_u8_batch" => run(rounds, copy_map_u8_batch, to_u8, to_u8, bits_u8, 127, 8192),
        "add_fold_f32_2d_fixed" => run(
            rounds,
            add_fold_f32_2d_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "madd_map_f32_overlap_fixed" => run(
            rounds,
            madd_map_f32_overlap_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "max_fold_f32_conditional_fixed" => run(
            rounds,
            max_fold_f32_conditional_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "min_fold_f32_conditional_runtime" => run(
            rounds,
            min_fold_f32_conditional_runtime,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "copy_map_f64_batch" => run(
            rounds,
            copy_map_f64_batch,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "copy_map_u32_overlap_fixed" => run(
            rounds,
            copy_map_u32_overlap_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "copy_map_f32_batch" => run(
            rounds,
            copy_map_f32_batch,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "add_fold_u16_u32_fixed" => run(
            rounds,
            add_fold_u16_u32_fixed,
            to_u16,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "add_map_u32_2d_fixed" => run(
            rounds,
            add_map_u32_2d_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "add_map_u32_overlap_runtime" => run(
            rounds,
            add_map_u32_overlap_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "copy_map_u32_2d_runtime" => run(
            rounds,
            copy_map_u32_2d_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "copy_map_u32_reverse_fixed" => run(
            rounds,
            copy_map_u32_reverse_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "min_fold_u32_conditional_fixed" => run(
            rounds,
            min_fold_u32_conditional_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "shl_map_u32_fixed" => run(
            rounds,
            shl_map_u32_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "add_map_u64_stride2_fixed" => run(
            rounds,
            add_map_u64_stride2_fixed,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "find_index_u64_sentinel_data" => run(
            rounds,
            find_index_u64_sentinel_data,
            to_u64,
            to_u64,
            bits_u64,
            0,
            8192,
        ),
        "add_map_f32_2d_fixed" => run(
            rounds,
            add_map_f32_2d_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "madd_scan_f32_fixed" => run(
            rounds,
            madd_scan_f32_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "copy_map_u16_fixed" => run(
            rounds,
            copy_map_u16_fixed,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "add_map_u32_scatter_runtime" => run(
            rounds,
            add_map_u32_scatter_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "add_map_u32_stride4_fixed" => run(
            rounds,
            add_map_u32_stride4_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "add_map_u64_early_runtime" => run(
            rounds,
            add_map_u64_early_runtime,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "add_fold_u64_fixed" => run(
            rounds,
            add_fold_u64_fixed,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "max_fold_u64_conditional_runtime" => run(
            rounds,
            max_fold_u64_conditional_runtime,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "add_fold_u8_u32_fixed" => run(
            rounds,
            add_fold_u8_u32_fixed,
            to_u8,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "select_map_u8_conditional_fixed" => run(
            rounds,
            select_map_u8_conditional_fixed,
            to_u8,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "copy_map_f32_runtime" => run(
            rounds,
            copy_map_f32_runtime,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "mul_map_f32_batch" => run(
            rounds,
            mul_map_f32_batch,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "add_fold_f64_2d_fixed" => run(
            rounds,
            add_fold_f64_2d_fixed,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "copy_map_f64_runtime" => run(
            rounds,
            copy_map_f64_runtime,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "add_map_u16_early_fixed" => run(
            rounds,
            add_map_u16_early_fixed,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "madd_fold_u16_u64_runtime" => run(
            rounds,
            madd_fold_u16_u64_runtime,
            to_u16,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "add_fold_u32_stride4_fixed" => run(
            rounds,
            add_fold_u32_stride4_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "copy_map_u32_gather_runtime" => run(
            rounds,
            copy_map_u32_gather_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "copy_map_u32_overlap_runtime" => run(
            rounds,
            copy_map_u32_overlap_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "madd_fold_u32_2d_fixed" => run(
            rounds,
            madd_fold_u32_2d_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "madd_fold_u32_runtime" => run(
            rounds,
            madd_fold_u32_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "select_map_u32_conditional_batch" => run(
            rounds,
            select_map_u32_conditional_batch,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "sub_map_u32_batch" => run(
            rounds,
            sub_map_u32_batch,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "select_fold_u64_reverse_conditional_fixed" => run(
            rounds,
            select_fold_u64_reverse_conditional_fixed,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "add_fold_u8_u32_runtime" => run(
            rounds,
            add_fold_u8_u32_runtime,
            to_u8,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "madd_map_u8_runtime" => run(
            rounds,
            madd_map_u8_runtime,
            to_u8,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "max_map_f32_conditional_fixed" => run(
            rounds,
            max_map_f32_conditional_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "min_fold_f32_conditional_fixed" => run(
            rounds,
            min_fold_f32_conditional_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "mul_fold_f32_fixed" => run(
            rounds,
            mul_fold_f32_fixed,
            factor_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "select_fold_f32_conditional_fixed" => run(
            rounds,
            select_fold_f32_conditional_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "copy_map_f64_fixed" => run(
            rounds,
            copy_map_f64_fixed,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "add_map_u16_early_runtime" => run(
            rounds,
            add_map_u16_early_runtime,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "add_map_u32_stride2_runtime" => run(
            rounds,
            add_map_u32_stride2_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "add_scan_u32_runtime" => run(
            rounds,
            add_scan_u32_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "copy_map_u32_2d_fixed" => run(
            rounds,
            copy_map_u32_2d_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "copy_map_u32_stride2_fixed" => run(
            rounds,
            copy_map_u32_stride2_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "copy_map_u32_stride4_fixed" => run(
            rounds,
            copy_map_u32_stride4_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "udiv_map_u32_batch" => run(
            rounds,
            udiv_map_u32_batch,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "add_map_u32_u8_fixed" => run(
            rounds,
            add_map_u32_u8_fixed,
            to_u32,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "select_fold_u64_conditional_fixed" => run(
            rounds,
            select_fold_u64_conditional_fixed,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "select_fold_u8_u32_conditional_runtime" => run(
            rounds,
            select_fold_u8_u32_conditional_runtime,
            to_u8,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "lshr_map_u8_fixed" => run(rounds, lshr_map_u8_fixed, to_u8, to_u8, bits_u8, 127, 8192),
        "add_scan_f32_fixed" => run(
            rounds,
            add_scan_f32_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "copy_map_f32_gather_fixed" => run(
            rounds,
            copy_map_f32_gather_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "add_fold_u16_runtime" => run(
            rounds,
            add_fold_u16_runtime,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "add_map_u16_batch" => run(
            rounds,
            add_map_u16_batch,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "add_map_u16_u8_fixed" => run(
            rounds,
            add_map_u16_u8_fixed,
            to_u16,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "add_fold_u32_reverse_fixed" => run(
            rounds,
            add_fold_u32_reverse_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "add_fold_u32_early_runtime" => run(
            rounds,
            add_fold_u32_early_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "copy_map_u32_stride2_runtime" => run(
            rounds,
            copy_map_u32_stride2_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "copy_map_u32_early_fixed" => run(
            rounds,
            copy_map_u32_early_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "mul_fold_u32_runtime" => run(
            rounds,
            mul_fold_u32_runtime,
            factor_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "mul_map_u32_fixed" => run(
            rounds,
            mul_map_u32_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "xor_fold_u32_runtime" => run(
            rounds,
            xor_fold_u32_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "add_fold_u32_u64_runtime" => run(
            rounds,
            add_fold_u32_u64_runtime,
            to_u32,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "select_fold_u64_u32_conditional_runtime" => run(
            rounds,
            select_fold_u64_u32_conditional_runtime,
            to_u64,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "copy_map_u64_stride2_fixed" => run(
            rounds,
            copy_map_u64_stride2_fixed,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "madd_fold_u8_u64_runtime" => run(
            rounds,
            madd_fold_u8_u64_runtime,
            to_u8,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "copy_map_f32_gather_runtime" => run(
            rounds,
            copy_map_f32_gather_runtime,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "copy_map_f32_conditional_fixed" => run(
            rounds,
            copy_map_f32_conditional_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "madd_map_f32_2d_fixed" => run(
            rounds,
            madd_map_f32_2d_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "mul_fold_f32_runtime" => run(
            rounds,
            mul_fold_f32_runtime,
            factor_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "sub_map_f32_batch" => run(
            rounds,
            sub_map_f32_batch,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "add_map_f64_2d_fixed" => run(
            rounds,
            add_map_f64_2d_fixed,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "add_map_f64_stride2_fixed" => run(
            rounds,
            add_map_f64_stride2_fixed,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "add_map_u16_runtime" => run(
            rounds,
            add_map_u16_runtime,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "shl_map_u16_batch" => run(
            rounds,
            shl_map_u16_batch,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "find_index_u16_u64_sentinel_data" => run(
            rounds,
            find_index_u16_u64_sentinel_data,
            to_u16,
            to_u64,
            bits_u64,
            0,
            8192,
        ),
        "add_fold_u32_conditional_runtime" => run(
            rounds,
            add_fold_u32_conditional_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "and_map_u32_fixed" => run(
            rounds,
            and_map_u32_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "copy_map_u32_gather_fixed" => run(
            rounds,
            copy_map_u32_gather_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "min_map_u32_conditional_runtime" => run(
            rounds,
            min_map_u32_conditional_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "shl_map_u32_runtime" => run(
            rounds,
            shl_map_u32_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "mul_map_u64_fixed" => run(
            rounds,
            mul_map_u64_fixed,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "select_map_u64_conditional_batch" => run(
            rounds,
            select_map_u64_conditional_batch,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "add_map_u64_u8_fixed" => run(
            rounds,
            add_map_u64_u8_fixed,
            to_u64,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "add_fold_u8_u16_fixed" => run(
            rounds,
            add_fold_u8_u16_fixed,
            to_u8,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "add_map_u8_u16_fixed" => run(
            rounds,
            add_map_u8_u16_fixed,
            to_u8,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "add_map_u8_u64_fixed" => run(
            rounds,
            add_map_u8_u64_fixed,
            to_u8,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "add_map_u8_stride2_fixed" => run(
            rounds,
            add_map_u8_stride2_fixed,
            to_u8,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "mul_map_u8_runtime" => run(rounds, mul_map_u8_runtime, to_u8, to_u8, bits_u8, 127, 8192),
        "div_map_f64_runtime" => run(
            rounds,
            div_map_f64_runtime,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "add_map_u64_stride3_fixed" => run(
            rounds,
            add_map_u64_stride3_fixed,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "sign_map_i8_i32_runtime" => run(
            rounds,
            sign_map_i8_i32_runtime,
            to_i8,
            to_i32,
            bits_i32,
            127,
            8192,
        ),
        "zero_map_u8_u32_fixed" => run(
            rounds,
            zero_map_u8_u32_fixed,
            to_u8,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "div_map_f32_batch" => run(
            rounds,
            div_map_f32_batch,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "sign_map_i16_i32_runtime" => run(
            rounds,
            sign_map_i16_i32_runtime,
            to_i16,
            to_i32,
            bits_i32,
            127,
            8192,
        ),
        "narrow_map_u16_u8_fixed" => run(
            rounds,
            narrow_map_u16_u8_fixed,
            to_u16,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "narrow_map_u32_u16_batch" => run(
            rounds,
            narrow_map_u32_u16_batch,
            to_u32,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "narrow_map_u32_u16_fixed" => run(
            rounds,
            narrow_map_u32_u16_fixed,
            to_u32,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "zero_map_u8_u16_fixed" => run(
            rounds,
            zero_map_u8_u16_fixed,
            to_u8,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "zero_map_u8_u32_runtime" => run(
            rounds,
            zero_map_u8_u32_runtime,
            to_u8,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "zero_map_u8_u64_fixed" => run(
            rounds,
            zero_map_u8_u64_fixed,
            to_u8,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "abs_map_f64_2d_runtime" => run(
            rounds,
            abs_map_f64_2d_runtime,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "abs_map_i8_runtime" => run(rounds, abs_map_i8_runtime, to_i8, to_i8, bits_i8, 127, 8192),
        "add_fold_f32_stride2_runtime" => run(
            rounds,
            add_fold_f32_stride2_runtime,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "add_fold_f32_stride4_conditional_runtime" => run(
            rounds,
            add_fold_f32_stride4_conditional_runtime,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "add_fold_f32_stride4_fixed" => run(
            rounds,
            add_fold_f32_stride4_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "add_fold_f64_conditional_runtime" => run(
            rounds,
            add_fold_f64_conditional_runtime,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "add_fold_f64_reverse_runtime" => run(
            rounds,
            add_fold_f64_reverse_runtime,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "add_fold_f64_stride4_fixed" => run(
            rounds,
            add_fold_f64_stride4_fixed,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "add_fold_u16_fixed" => run(
            rounds,
            add_fold_u16_fixed,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "add_fold_u16_stride4_runtime" => run(
            rounds,
            add_fold_u16_stride4_runtime,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "add_fold_u32_2d_fixed" => run(
            rounds,
            add_fold_u32_2d_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "add_fold_u32_conditional_fixed" => run(
            rounds,
            add_fold_u32_conditional_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "add_fold_u32_gather_conditional_fixed" => run(
            rounds,
            add_fold_u32_gather_conditional_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "add_fold_u32_gather_fixed" => run(
            rounds,
            add_fold_u32_gather_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "add_fold_u32_stride2_fixed" => run(
            rounds,
            add_fold_u32_stride2_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "add_fold_u32_stride2_runtime" => run(
            rounds,
            add_fold_u32_stride2_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "add_fold_u32_stride3_fixed" => run(
            rounds,
            add_fold_u32_stride3_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "add_fold_u32_u64_fixed" => run(
            rounds,
            add_fold_u32_u64_fixed,
            to_u32,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "add_fold_u32_u8_gather_runtime" => run(
            rounds,
            add_fold_u32_u8_gather_runtime,
            to_u32,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "add_fold_u64_gather_fixed" => run(
            rounds,
            add_fold_u64_gather_fixed,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "add_fold_u64_reverse_fixed" => run(
            rounds,
            add_fold_u64_reverse_fixed,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "add_fold_u64_u32_2d_fixed" => run(
            rounds,
            add_fold_u64_u32_2d_fixed,
            to_u64,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "add_fold_u64_u32_runtime" => run(
            rounds,
            add_fold_u64_u32_runtime,
            to_u64,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "add_fold_u8_fixed" => run(rounds, add_fold_u8_fixed, to_u8, to_u8, bits_u8, 127, 8192),
        "add_fold_u8_runtime" => run(
            rounds,
            add_fold_u8_runtime,
            to_u8,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "add_fold_u8_u32_conditional_fixed" => run(
            rounds,
            add_fold_u8_u32_conditional_fixed,
            to_u8,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "add_fold_u8_u64_fixed" => run(
            rounds,
            add_fold_u8_u64_fixed,
            to_u8,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "add_map_f32_2d_runtime" => run(
            rounds,
            add_map_f32_2d_runtime,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "add_map_f32_conditional_fixed" => run(
            rounds,
            add_map_f32_conditional_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "add_map_f32_early_batch" => run(
            rounds,
            add_map_f32_early_batch,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "add_map_f32_early_runtime" => run(
            rounds,
            add_map_f32_early_runtime,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "add_map_f32_overlap_runtime" => run(
            rounds,
            add_map_f32_overlap_runtime,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "add_map_f32_reverse_fixed" => run(
            rounds,
            add_map_f32_reverse_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "add_map_f32_scatter_fixed" => run(
            rounds,
            add_map_f32_scatter_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "add_map_f64_conditional_fixed" => run(
            rounds,
            add_map_f64_conditional_fixed,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "add_map_f64_conditional_runtime" => run(
            rounds,
            add_map_f64_conditional_runtime,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "add_map_f64_f32_batch" => run(
            rounds,
            add_map_f64_f32_batch,
            to_f64,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "add_map_f64_stride3_runtime" => run(
            rounds,
            add_map_f64_stride3_runtime,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "add_map_f64_stride4_fixed" => run(
            rounds,
            add_map_f64_stride4_fixed,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "add_map_f64_stride4_runtime" => run(
            rounds,
            add_map_f64_stride4_runtime,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "add_map_u16_2d_conditional_fixed" => run(
            rounds,
            add_map_u16_2d_conditional_fixed,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "add_map_u16_2d_fixed" => run(
            rounds,
            add_map_u16_2d_fixed,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "add_map_u16_overlap_fixed" => run(
            rounds,
            add_map_u16_overlap_fixed,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "add_map_u16_stride2_fixed" => run(
            rounds,
            add_map_u16_stride2_fixed,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "add_map_u16_stride3_fixed" => run(
            rounds,
            add_map_u16_stride3_fixed,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "add_map_u16_stride4_fixed" => run(
            rounds,
            add_map_u16_stride4_fixed,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "add_map_u16_u32_batch" => run(
            rounds,
            add_map_u16_u32_batch,
            to_u16,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "add_map_u16_u32_fixed" => run(
            rounds,
            add_map_u16_u32_fixed,
            to_u16,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "add_map_u32_2d_runtime" => run(
            rounds,
            add_map_u32_2d_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "add_map_u32_early_fixed" => run(
            rounds,
            add_map_u32_early_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "add_map_u32_gather_conditional_fixed" => run(
            rounds,
            add_map_u32_gather_conditional_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "add_map_u32_gather_conditional_runtime" => run(
            rounds,
            add_map_u32_gather_conditional_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "add_map_u32_gather_fixed" => run(
            rounds,
            add_map_u32_gather_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "add_map_u32_gather_runtime" => run(
            rounds,
            add_map_u32_gather_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "add_map_u32_stride2_conditional_fixed" => run(
            rounds,
            add_map_u32_stride2_conditional_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "add_map_u32_stride4_conditional_runtime" => run(
            rounds,
            add_map_u32_stride4_conditional_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "add_map_u32_stride4_runtime" => run(
            rounds,
            add_map_u32_stride4_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "add_map_u32_u16_batch" => run(
            rounds,
            add_map_u32_u16_batch,
            to_u32,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "add_map_u32_u16_runtime" => run(
            rounds,
            add_map_u32_u16_runtime,
            to_u32,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "add_map_u32_u64_gather_fixed" => run(
            rounds,
            add_map_u32_u64_gather_fixed,
            to_u32,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "add_map_u32_u64_runtime" => run(
            rounds,
            add_map_u32_u64_runtime,
            to_u32,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "add_map_u32_u8_2d_fixed" => run(
            rounds,
            add_map_u32_u8_2d_fixed,
            to_u32,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "add_map_u32_u8_stride2_fixed" => run(
            rounds,
            add_map_u32_u8_stride2_fixed,
            to_u32,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "add_map_u64_gather_runtime" => run(
            rounds,
            add_map_u64_gather_runtime,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "add_map_u64_stride4_runtime" => run(
            rounds,
            add_map_u64_stride4_runtime,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "add_map_u64_u8_runtime" => run(
            rounds,
            add_map_u64_u8_runtime,
            to_u64,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "add_map_u8_2d_fixed" => run(
            rounds,
            add_map_u8_2d_fixed,
            to_u8,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "add_map_u8_2d_runtime" => run(
            rounds,
            add_map_u8_2d_runtime,
            to_u8,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "add_map_u8_batch" => run(rounds, add_map_u8_batch, to_u8, to_u8, bits_u8, 127, 8192),
        "add_map_u8_early_runtime" => run(
            rounds,
            add_map_u8_early_runtime,
            to_u8,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "add_map_u8_overlap_fixed" => run(
            rounds,
            add_map_u8_overlap_fixed,
            to_u8,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "add_map_u8_overlap_runtime" => run(
            rounds,
            add_map_u8_overlap_runtime,
            to_u8,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "add_map_u8_stride2_runtime" => run(
            rounds,
            add_map_u8_stride2_runtime,
            to_u8,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "add_map_u8_stride4_runtime" => run(
            rounds,
            add_map_u8_stride4_runtime,
            to_u8,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "add_map_u8_u32_2d_fixed" => run(
            rounds,
            add_map_u8_u32_2d_fixed,
            to_u8,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "add_map_u8_u32_stride2_fixed" => run(
            rounds,
            add_map_u8_u32_stride2_fixed,
            to_u8,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "add_map_u8_u64_runtime" => run(
            rounds,
            add_map_u8_u64_runtime,
            to_u8,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "and_fold_u32_fixed" => run(
            rounds,
            and_fold_u32_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "and_fold_u32_stride4_fixed" => run(
            rounds,
            and_fold_u32_stride4_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "and_fold_u64_u32_stride3_fixed" => run(
            rounds,
            and_fold_u64_u32_stride3_fixed,
            to_u64,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "and_map_u32_batch" => run(
            rounds,
            and_map_u32_batch,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "and_map_u32_early_runtime" => run(
            rounds,
            and_map_u32_early_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "and_map_u32_overlap_runtime" => run(
            rounds,
            and_map_u32_overlap_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "and_map_u32_runtime" => run(
            rounds,
            and_map_u32_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "and_map_u8_fixed" => run(rounds, and_map_u8_fixed, to_u8, to_u8, bits_u8, 127, 8192),
        "and_map_u8_runtime" => run(rounds, and_map_u8_runtime, to_u8, to_u8, bits_u8, 127, 8192),
        "and_map_u8_u64_2d_fixed" => run(
            rounds,
            and_map_u8_u64_2d_fixed,
            to_u8,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "ashr_map_i16_fixed" => run(
            rounds,
            ashr_map_i16_fixed,
            to_i16,
            to_i16,
            bits_i16,
            127,
            8192,
        ),
        "ashr_map_i16_i8_conditional_runtime" => run(
            rounds,
            ashr_map_i16_i8_conditional_runtime,
            to_i16,
            to_i8,
            bits_i8,
            127,
            8192,
        ),
        "ashr_map_i16_stride4_fixed" => run(
            rounds,
            ashr_map_i16_stride4_fixed,
            to_i16,
            to_i16,
            bits_i16,
            127,
            8192,
        ),
        "ashr_map_i32_batch" => run(
            rounds,
            ashr_map_i32_batch,
            to_i32,
            to_i32,
            bits_i32,
            127,
            8192,
        ),
        "ashr_map_i32_i64_fixed" => run(
            rounds,
            ashr_map_i32_i64_fixed,
            to_i32,
            to_i64,
            bits_i64,
            127,
            8192,
        ),
        "ashr_map_i32_scatter_runtime" => run(
            rounds,
            ashr_map_i32_scatter_runtime,
            to_i32,
            to_i32,
            bits_i32,
            127,
            8192,
        ),
        "avg_map_u16_conditional_fixed" => run(
            rounds,
            avg_map_u16_conditional_fixed,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "avg_map_u32_fixed" => run(
            rounds,
            avg_map_u32_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "avg_map_u32_gather_runtime" => run(
            rounds,
            avg_map_u32_gather_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "avg_map_u32_runtime" => run(
            rounds,
            avg_map_u32_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "avg_map_u32_u64_batch" => run(
            rounds,
            avg_map_u32_u64_batch,
            to_u32,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "avg_map_u8_batch" => run(rounds, avg_map_u8_batch, to_u8, to_u8, bits_u8, 127, 8192),
        "avg_map_u8_fixed" => run(rounds, avg_map_u8_fixed, to_u8, to_u8, bits_u8, 127, 8192),
        "avg_map_u8_overlap_conditional_fixed" => run(
            rounds,
            avg_map_u8_overlap_conditional_fixed,
            to_u8,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "avg_map_u8_runtime" => run(rounds, avg_map_u8_runtime, to_u8, to_u8, bits_u8, 127, 8192),
        "avg_map_u8_u16_fixed" => run(
            rounds,
            avg_map_u8_u16_fixed,
            to_u8,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "avg_map_u8_u32_fixed" => run(
            rounds,
            avg_map_u8_u32_fixed,
            to_u8,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "copy_map_f32_fixed" => run(
            rounds,
            copy_map_f32_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "copy_map_f32_overlap_fixed" => run(
            rounds,
            copy_map_f32_overlap_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "copy_map_f32_reverse_fixed" => run(
            rounds,
            copy_map_f32_reverse_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "copy_map_f32_scatter_fixed" => run(
            rounds,
            copy_map_f32_scatter_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "copy_map_f64_stride2_fixed" => run(
            rounds,
            copy_map_f64_stride2_fixed,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "copy_map_f64_stride4_runtime" => run(
            rounds,
            copy_map_f64_stride4_runtime,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "copy_map_u16_2d_fixed" => run(
            rounds,
            copy_map_u16_2d_fixed,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "copy_map_u16_batch" => run(
            rounds,
            copy_map_u16_batch,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "copy_map_u16_early_batch" => run(
            rounds,
            copy_map_u16_early_batch,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "copy_map_u16_gather_fixed" => run(
            rounds,
            copy_map_u16_gather_fixed,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "copy_map_u16_reverse_runtime" => run(
            rounds,
            copy_map_u16_reverse_runtime,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "copy_map_u16_runtime" => run(
            rounds,
            copy_map_u16_runtime,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "copy_map_u16_stride2_conditional_runtime" => run(
            rounds,
            copy_map_u16_stride2_conditional_runtime,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "copy_map_u16_stride4_fixed" => run(
            rounds,
            copy_map_u16_stride4_fixed,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "copy_map_u32_early_batch" => run(
            rounds,
            copy_map_u32_early_batch,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "copy_map_u32_early_runtime" => run(
            rounds,
            copy_map_u32_early_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "copy_map_u32_gather_conditional_fixed" => run(
            rounds,
            copy_map_u32_gather_conditional_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "copy_map_u32_stride4_conditional_fixed" => run(
            rounds,
            copy_map_u32_stride4_conditional_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "copy_map_u32_stride4_runtime" => run(
            rounds,
            copy_map_u32_stride4_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "copy_map_u64_2d_fixed" => run(
            rounds,
            copy_map_u64_2d_fixed,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "copy_map_u64_batch" => run(
            rounds,
            copy_map_u64_batch,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "copy_map_u64_early_fixed" => run(
            rounds,
            copy_map_u64_early_fixed,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "copy_map_u64_gather_conditional_fixed" => run(
            rounds,
            copy_map_u64_gather_conditional_fixed,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "copy_map_u64_gather_conditional_runtime" => run(
            rounds,
            copy_map_u64_gather_conditional_runtime,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "copy_map_u64_stride3_fixed" => run(
            rounds,
            copy_map_u64_stride3_fixed,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "copy_map_u8_2d_fixed" => run(
            rounds,
            copy_map_u8_2d_fixed,
            to_u8,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "copy_map_u8_conditional_fixed" => run(
            rounds,
            copy_map_u8_conditional_fixed,
            to_u8,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "copy_map_u8_gather_fixed" => run(
            rounds,
            copy_map_u8_gather_fixed,
            to_u8,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "copy_map_u8_overlap_fixed" => run(
            rounds,
            copy_map_u8_overlap_fixed,
            to_u8,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "copy_map_u8_overlap_runtime" => run(
            rounds,
            copy_map_u8_overlap_runtime,
            to_u8,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "copy_map_u8_reverse_fixed" => run(
            rounds,
            copy_map_u8_reverse_fixed,
            to_u8,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "copy_map_u8_stride3_runtime" => run(
            rounds,
            copy_map_u8_stride3_runtime,
            to_u8,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "ctpop_map_u64_u32_stride4_fixed" => run(
            rounds,
            ctpop_map_u64_u32_stride4_fixed,
            to_u64,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "ctpop_map_u8_fixed" => run(rounds, ctpop_map_u8_fixed, to_u8, to_u8, bits_u8, 127, 8192),
        "div_map_f32_fixed" => run(
            rounds,
            div_map_f32_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "div_map_f64_batch" => run(
            rounds,
            div_map_f64_batch,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "div_map_f64_fixed" => run(
            rounds,
            div_map_f64_fixed,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "fill_map_f32_batch" => run(
            rounds,
            fill_map_f32_batch,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "fill_map_f32_fixed" => run(
            rounds,
            fill_map_f32_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "fill_map_f32_reverse_fixed" => run(
            rounds,
            fill_map_f32_reverse_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "fill_map_f64_2d_fixed" => run(
            rounds,
            fill_map_f64_2d_fixed,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "fill_map_f64_2d_runtime" => run(
            rounds,
            fill_map_f64_2d_runtime,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "fill_map_f64_batch" => run(
            rounds,
            fill_map_f64_batch,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "fill_map_f64_fixed" => run(
            rounds,
            fill_map_f64_fixed,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "fill_map_f64_stride2_runtime" => run(
            rounds,
            fill_map_f64_stride2_runtime,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "fill_map_u16_2d_fixed" => run(
            rounds,
            fill_map_u16_2d_fixed,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "fill_map_u16_batch" => run(
            rounds,
            fill_map_u16_batch,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "fill_map_u16_fixed" => run(
            rounds,
            fill_map_u16_fixed,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "fill_map_u16_reverse_fixed" => run(
            rounds,
            fill_map_u16_reverse_fixed,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "fill_map_u16_stride4_fixed" => run(
            rounds,
            fill_map_u16_stride4_fixed,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "fill_map_u32_2d_fixed" => run(
            rounds,
            fill_map_u32_2d_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "fill_map_u32_batch" => run(
            rounds,
            fill_map_u32_batch,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "fill_map_u32_conditional_fixed" => run(
            rounds,
            fill_map_u32_conditional_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "fill_map_u32_fixed" => run(
            rounds,
            fill_map_u32_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "fill_map_u32_runtime" => run(
            rounds,
            fill_map_u32_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "fill_map_u32_scatter_fixed" => run(
            rounds,
            fill_map_u32_scatter_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "fill_map_u32_stride2_fixed" => run(
            rounds,
            fill_map_u32_stride2_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "fill_map_u64_2d_conditional_fixed" => run(
            rounds,
            fill_map_u64_2d_conditional_fixed,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "fill_map_u64_batch" => run(
            rounds,
            fill_map_u64_batch,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "fill_map_u64_fixed" => run(
            rounds,
            fill_map_u64_fixed,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "fill_map_u64_stride4_fixed" => run(
            rounds,
            fill_map_u64_stride4_fixed,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "fill_map_u8_conditional_fixed" => run(
            rounds,
            fill_map_u8_conditional_fixed,
            to_u8,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "fill_map_u8_conditional_runtime" => run(
            rounds,
            fill_map_u8_conditional_runtime,
            to_u8,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "fill_map_u8_fixed" => run(rounds, fill_map_u8_fixed, to_u8, to_u8, bits_u8, 127, 8192),
        "fill_map_u8_runtime" => run(
            rounds,
            fill_map_u8_runtime,
            to_u8,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "fill_map_u8_stride2_fixed" => run(
            rounds,
            fill_map_u8_stride2_fixed,
            to_u8,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "fill_map_u8_stride4_fixed" => run(
            rounds,
            fill_map_u8_stride4_fixed,
            to_u8,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "find_index_f64_u64_sentinel_data" => run(
            rounds,
            find_index_f64_u64_sentinel_data,
            to_f64,
            to_u64,
            bits_u64,
            0,
            8192,
        ),
        "iota_map_f32_2d_fixed" => run(
            rounds,
            iota_map_f32_2d_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "iota_map_f32_2d_runtime" => run(
            rounds,
            iota_map_f32_2d_runtime,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "iota_map_f32_batch" => run(
            rounds,
            iota_map_f32_batch,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "iota_map_f32_fixed" => run(
            rounds,
            iota_map_f32_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "iota_map_f32_runtime" => run(
            rounds,
            iota_map_f32_runtime,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "iota_map_f32_stride2_fixed" => run(
            rounds,
            iota_map_f32_stride2_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "iota_map_f64_batch" => run(
            rounds,
            iota_map_f64_batch,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "iota_map_f64_fixed" => run(
            rounds,
            iota_map_f64_fixed,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "iota_map_u16_fixed" => run(
            rounds,
            iota_map_u16_fixed,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "iota_map_u16_stride2_fixed" => run(
            rounds,
            iota_map_u16_stride2_fixed,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "iota_map_u32_2d_runtime" => run(
            rounds,
            iota_map_u32_2d_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "iota_map_u32_batch" => run(
            rounds,
            iota_map_u32_batch,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "iota_map_u32_conditional_fixed" => run(
            rounds,
            iota_map_u32_conditional_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "iota_map_u32_fixed" => run(
            rounds,
            iota_map_u32_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "iota_map_u32_runtime" => run(
            rounds,
            iota_map_u32_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "iota_map_u32_stride2_fixed" => run(
            rounds,
            iota_map_u32_stride2_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "iota_map_u32_stride4_runtime" => run(
            rounds,
            iota_map_u32_stride4_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "iota_map_u64_fixed" => run(
            rounds,
            iota_map_u64_fixed,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "iota_map_u64_reverse_fixed" => run(
            rounds,
            iota_map_u64_reverse_fixed,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "iota_map_u64_runtime" => run(
            rounds,
            iota_map_u64_runtime,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "iota_map_u8_fixed" => run(rounds, iota_map_u8_fixed, to_u8, to_u8, bits_u8, 127, 8192),
        "iota_map_u8_runtime" => run(
            rounds,
            iota_map_u8_runtime,
            to_u8,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "iota_map_u8_stride2_fixed" => run(
            rounds,
            iota_map_u8_stride2_fixed,
            to_u8,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "iota_map_u8_stride2_runtime" => run(
            rounds,
            iota_map_u8_stride2_runtime,
            to_u8,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "lshr_map_u16_fixed" => run(
            rounds,
            lshr_map_u16_fixed,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "lshr_map_u32_fixed" => run(
            rounds,
            lshr_map_u32_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "lshr_map_u32_u16_conditional_fixed" => run(
            rounds,
            lshr_map_u32_u16_conditional_fixed,
            to_u32,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "lshr_map_u32_u8_stride4_runtime" => run(
            rounds,
            lshr_map_u32_u8_stride4_runtime,
            to_u32,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "madd_fold_f32_conditional_runtime" => run(
            rounds,
            madd_fold_f32_conditional_runtime,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "madd_fold_f32_f64_runtime" => run(
            rounds,
            madd_fold_f32_f64_runtime,
            to_f32,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "madd_fold_f32_gather_fixed" => run(
            rounds,
            madd_fold_f32_gather_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "madd_fold_f32_gather_runtime" => run(
            rounds,
            madd_fold_f32_gather_runtime,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "madd_fold_f32_stride4_fixed" => run(
            rounds,
            madd_fold_f32_stride4_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "madd_fold_f64_conditional_runtime" => run(
            rounds,
            madd_fold_f64_conditional_runtime,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "madd_fold_f64_gather_runtime" => run(
            rounds,
            madd_fold_f64_gather_runtime,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "madd_fold_f64_reverse_fixed" => run(
            rounds,
            madd_fold_f64_reverse_fixed,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "madd_fold_f64_stride2_runtime" => run(
            rounds,
            madd_fold_f64_stride2_runtime,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "madd_fold_f64_stride4_fixed" => run(
            rounds,
            madd_fold_f64_stride4_fixed,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "madd_fold_u16_fixed" => run(
            rounds,
            madd_fold_u16_fixed,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "madd_fold_u16_u32_2d_fixed" => run(
            rounds,
            madd_fold_u16_u32_2d_fixed,
            to_u16,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "madd_fold_u16_u32_stride2_runtime" => run(
            rounds,
            madd_fold_u16_u32_stride2_runtime,
            to_u16,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "madd_fold_u16_u32_stride3_runtime" => run(
            rounds,
            madd_fold_u16_u32_stride3_runtime,
            to_u16,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "madd_fold_u16_u64_conditional_fixed" => run(
            rounds,
            madd_fold_u16_u64_conditional_fixed,
            to_u16,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "madd_fold_u32_conditional_fixed" => run(
            rounds,
            madd_fold_u32_conditional_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "madd_fold_u32_conditional_runtime" => run(
            rounds,
            madd_fold_u32_conditional_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "madd_fold_u32_gather_runtime" => run(
            rounds,
            madd_fold_u32_gather_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "madd_fold_u32_stride3_runtime" => run(
            rounds,
            madd_fold_u32_stride3_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "madd_fold_u32_stride4_fixed" => run(
            rounds,
            madd_fold_u32_stride4_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "madd_fold_u32_u64_conditional_fixed" => run(
            rounds,
            madd_fold_u32_u64_conditional_fixed,
            to_u32,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "madd_fold_u32_u64_fixed" => run(
            rounds,
            madd_fold_u32_u64_fixed,
            to_u32,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "madd_fold_u32_u64_runtime" => run(
            rounds,
            madd_fold_u32_u64_runtime,
            to_u32,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "madd_map_f32_conditional_runtime" => run(
            rounds,
            madd_map_f32_conditional_runtime,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "madd_map_f32_early_fixed" => run(
            rounds,
            madd_map_f32_early_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "madd_map_f32_early_runtime" => run(
            rounds,
            madd_map_f32_early_runtime,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "madd_map_f32_gather_conditional_fixed" => run(
            rounds,
            madd_map_f32_gather_conditional_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "madd_map_f32_gather_fixed" => run(
            rounds,
            madd_map_f32_gather_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "madd_map_f32_gather_runtime" => run(
            rounds,
            madd_map_f32_gather_runtime,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "madd_map_f32_overlap_conditional_fixed" => run(
            rounds,
            madd_map_f32_overlap_conditional_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "madd_map_f32_overlap_runtime" => run(
            rounds,
            madd_map_f32_overlap_runtime,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "madd_map_f32_reverse_fixed" => run(
            rounds,
            madd_map_f32_reverse_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "madd_map_f32_reverse_runtime" => run(
            rounds,
            madd_map_f32_reverse_runtime,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "madd_map_f32_scatter_fixed" => run(
            rounds,
            madd_map_f32_scatter_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "madd_map_f32_stride2_fixed" => run(
            rounds,
            madd_map_f32_stride2_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "madd_map_f32_stride2_runtime" => run(
            rounds,
            madd_map_f32_stride2_runtime,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "madd_map_f32_stride4_runtime" => run(
            rounds,
            madd_map_f32_stride4_runtime,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "madd_map_f64_conditional_fixed" => run(
            rounds,
            madd_map_f64_conditional_fixed,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "madd_map_f64_early_batch" => run(
            rounds,
            madd_map_f64_early_batch,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "madd_map_f64_overlap_fixed" => run(
            rounds,
            madd_map_f64_overlap_fixed,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "madd_map_f64_scatter_runtime" => run(
            rounds,
            madd_map_f64_scatter_runtime,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "madd_map_u16_batch" => run(
            rounds,
            madd_map_u16_batch,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "madd_map_u16_conditional_fixed" => run(
            rounds,
            madd_map_u16_conditional_fixed,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "madd_map_u16_overlap_conditional_runtime" => run(
            rounds,
            madd_map_u16_overlap_conditional_runtime,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "madd_map_u16_runtime" => run(
            rounds,
            madd_map_u16_runtime,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "madd_map_u16_stride2_fixed" => run(
            rounds,
            madd_map_u16_stride2_fixed,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "madd_map_u32_conditional_fixed" => run(
            rounds,
            madd_map_u32_conditional_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "madd_map_u32_overlap_fixed" => run(
            rounds,
            madd_map_u32_overlap_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "madd_map_u32_overlap_runtime" => run(
            rounds,
            madd_map_u32_overlap_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "madd_map_u32_stride2_fixed" => run(
            rounds,
            madd_map_u32_stride2_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "madd_map_u32_stride2_runtime" => run(
            rounds,
            madd_map_u32_stride2_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "madd_map_u32_stride3_fixed" => run(
            rounds,
            madd_map_u32_stride3_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "madd_map_u32_stride4_fixed" => run(
            rounds,
            madd_map_u32_stride4_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "madd_map_u32_u64_runtime" => run(
            rounds,
            madd_map_u32_u64_runtime,
            to_u32,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "madd_map_u64_batch" => run(
            rounds,
            madd_map_u64_batch,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "madd_map_u64_fixed" => run(
            rounds,
            madd_map_u64_fixed,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "madd_map_u8_fixed" => run(rounds, madd_map_u8_fixed, to_u8, to_u8, bits_u8, 127, 8192),
        "madd_map_u8_stride4_runtime" => run(
            rounds,
            madd_map_u8_stride4_runtime,
            to_u8,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "madd_map_u8_u64_fixed" => run(
            rounds,
            madd_map_u8_u64_fixed,
            to_u8,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "madd_map_u8_u64_runtime" => run(
            rounds,
            madd_map_u8_u64_runtime,
            to_u8,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "max_fold_f32_f64_conditional_fixed" => run(
            rounds,
            max_fold_f32_f64_conditional_fixed,
            to_f32,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "max_fold_f64_conditional_fixed" => run(
            rounds,
            max_fold_f64_conditional_fixed,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "max_fold_f64_conditional_runtime" => run(
            rounds,
            max_fold_f64_conditional_runtime,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "max_fold_f64_stride2_conditional_runtime" => run(
            rounds,
            max_fold_f64_stride2_conditional_runtime,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "max_fold_u16_conditional_fixed" => run(
            rounds,
            max_fold_u16_conditional_fixed,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "max_fold_u32_2d_conditional_fixed" => run(
            rounds,
            max_fold_u32_2d_conditional_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "max_fold_u32_stride2_conditional_runtime" => run(
            rounds,
            max_fold_u32_stride2_conditional_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "max_fold_u8_conditional_fixed" => run(
            rounds,
            max_fold_u8_conditional_fixed,
            to_u8,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "max_map_f32_stride2_conditional_runtime" => run(
            rounds,
            max_map_f32_stride2_conditional_runtime,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "max_map_f64_conditional_fixed" => run(
            rounds,
            max_map_f64_conditional_fixed,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "max_map_u32_conditional_fixed" => run(
            rounds,
            max_map_u32_conditional_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "min_fold_f64_conditional_runtime" => run(
            rounds,
            min_fold_f64_conditional_runtime,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "min_fold_f64_stride2_conditional_runtime" => run(
            rounds,
            min_fold_f64_stride2_conditional_runtime,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "min_fold_u16_u32_conditional_fixed" => run(
            rounds,
            min_fold_u16_u32_conditional_fixed,
            to_u16,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "min_fold_u64_u32_conditional_runtime" => run(
            rounds,
            min_fold_u64_u32_conditional_runtime,
            to_u64,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "min_fold_u8_u32_conditional_runtime" => run(
            rounds,
            min_fold_u8_u32_conditional_runtime,
            to_u8,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "min_map_f32_overlap_conditional_runtime" => run(
            rounds,
            min_map_f32_overlap_conditional_runtime,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "min_map_u16_conditional_fixed" => run(
            rounds,
            min_map_u16_conditional_fixed,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "min_map_u32_overlap_conditional_runtime" => run(
            rounds,
            min_map_u32_overlap_conditional_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "mul_fold_f32_conditional_fixed" => run(
            rounds,
            mul_fold_f32_conditional_fixed,
            factor_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "mul_fold_u32_2d_fixed" => run(
            rounds,
            mul_fold_u32_2d_fixed,
            factor_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "mul_fold_u32_conditional_fixed" => run(
            rounds,
            mul_fold_u32_conditional_fixed,
            factor_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "mul_fold_u8_fixed" => run(
            rounds,
            mul_fold_u8_fixed,
            factor_u8,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "mul_map_f32_conditional_fixed" => run(
            rounds,
            mul_map_f32_conditional_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "mul_map_f32_early_runtime" => run(
            rounds,
            mul_map_f32_early_runtime,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "mul_map_f32_overlap_fixed" => run(
            rounds,
            mul_map_f32_overlap_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "mul_map_f32_reverse_runtime" => run(
            rounds,
            mul_map_f32_reverse_runtime,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "mul_map_f32_stride2_fixed" => run(
            rounds,
            mul_map_f32_stride2_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "mul_map_f64_2d_fixed" => run(
            rounds,
            mul_map_f64_2d_fixed,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "mul_map_f64_2d_runtime" => run(
            rounds,
            mul_map_f64_2d_runtime,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "mul_map_f64_stride4_runtime" => run(
            rounds,
            mul_map_f64_stride4_runtime,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "mul_map_u16_fixed" => run(
            rounds,
            mul_map_u16_fixed,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "mul_map_u16_u32_batch" => run(
            rounds,
            mul_map_u16_u32_batch,
            to_u16,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "mul_map_u16_u32_runtime" => run(
            rounds,
            mul_map_u16_u32_runtime,
            to_u16,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "mul_map_u16_u32_stride2_runtime" => run(
            rounds,
            mul_map_u16_u32_stride2_runtime,
            to_u16,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "mul_map_u32_conditional_runtime" => run(
            rounds,
            mul_map_u32_conditional_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "mul_map_u32_early_runtime" => run(
            rounds,
            mul_map_u32_early_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "mul_map_u32_overlap_conditional_runtime" => run(
            rounds,
            mul_map_u32_overlap_conditional_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "mul_map_u32_overlap_runtime" => run(
            rounds,
            mul_map_u32_overlap_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "mul_map_u64_stride2_runtime" => run(
            rounds,
            mul_map_u64_stride2_runtime,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "mul_map_u8_fixed" => run(rounds, mul_map_u8_fixed, to_u8, to_u8, bits_u8, 127, 8192),
        "mul_map_u8_overlap_runtime" => run(
            rounds,
            mul_map_u8_overlap_runtime,
            to_u8,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "mul_map_u8_u16_fixed" => run(
            rounds,
            mul_map_u8_u16_fixed,
            to_u8,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "mul_map_u8_u16_runtime" => run(
            rounds,
            mul_map_u8_u16_runtime,
            to_u8,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "mul_map_u8_u16_stride2_runtime" => run(
            rounds,
            mul_map_u8_u16_stride2_runtime,
            to_u8,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "mul_map_u8_u32_fixed" => run(
            rounds,
            mul_map_u8_u32_fixed,
            to_u8,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "mul_map_u8_u32_runtime" => run(
            rounds,
            mul_map_u8_u32_runtime,
            to_u8,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "mul_map_u8_u32_stride2_fixed" => run(
            rounds,
            mul_map_u8_u32_stride2_fixed,
            to_u8,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "narrow_map_u16_u8_batch" => run(
            rounds,
            narrow_map_u16_u8_batch,
            to_u16,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "narrow_map_u16_u8_conditional_runtime" => run(
            rounds,
            narrow_map_u16_u8_conditional_runtime,
            to_u16,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "narrow_map_u32_u16_2d_fixed" => run(
            rounds,
            narrow_map_u32_u16_2d_fixed,
            to_u32,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "narrow_map_u32_u16_2d_runtime" => run(
            rounds,
            narrow_map_u32_u16_2d_runtime,
            to_u32,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "narrow_map_u32_u16_conditional_runtime" => run(
            rounds,
            narrow_map_u32_u16_conditional_runtime,
            to_u32,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "narrow_map_u32_u16_early_runtime" => run(
            rounds,
            narrow_map_u32_u16_early_runtime,
            to_u32,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "narrow_map_u32_u16_runtime" => run(
            rounds,
            narrow_map_u32_u16_runtime,
            to_u32,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "narrow_map_u32_u16_stride2_fixed" => run(
            rounds,
            narrow_map_u32_u16_stride2_fixed,
            to_u32,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "narrow_map_u32_u8_2d_runtime" => run(
            rounds,
            narrow_map_u32_u8_2d_runtime,
            to_u32,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "narrow_map_u32_u8_batch" => run(
            rounds,
            narrow_map_u32_u8_batch,
            to_u32,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "narrow_map_u32_u8_fixed" => run(
            rounds,
            narrow_map_u32_u8_fixed,
            to_u32,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "narrow_map_u32_u8_runtime" => run(
            rounds,
            narrow_map_u32_u8_runtime,
            to_u32,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "narrow_map_u32_u8_stride4_fixed" => run(
            rounds,
            narrow_map_u32_u8_stride4_fixed,
            to_u32,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "narrow_map_u64_u32_scatter_runtime" => run(
            rounds,
            narrow_map_u64_u32_scatter_runtime,
            to_u64,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "narrow_map_u64_u8_runtime" => run(
            rounds,
            narrow_map_u64_u8_runtime,
            to_u64,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "or_fold_u16_u32_fixed" => run(
            rounds,
            or_fold_u16_u32_fixed,
            to_u16,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "or_fold_u32_2d_fixed" => run(
            rounds,
            or_fold_u32_2d_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "or_fold_u32_fixed" => run(
            rounds,
            or_fold_u32_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "or_fold_u32_reverse_fixed" => run(
            rounds,
            or_fold_u32_reverse_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "or_fold_u8_fixed" => run(rounds, or_fold_u8_fixed, to_u8, to_u8, bits_u8, 127, 8192),
        "or_fold_u8_u32_runtime" => run(
            rounds,
            or_fold_u8_u32_runtime,
            to_u8,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "or_map_u32_batch" => run(
            rounds,
            or_map_u32_batch,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "or_map_u32_conditional_runtime" => run(
            rounds,
            or_map_u32_conditional_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "or_map_u32_early_runtime" => run(
            rounds,
            or_map_u32_early_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "or_map_u32_fixed" => run(
            rounds,
            or_map_u32_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "or_map_u32_runtime" => run(
            rounds,
            or_map_u32_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "or_map_u64_fixed" => run(
            rounds,
            or_map_u64_fixed,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "or_map_u64_runtime" => run(
            rounds,
            or_map_u64_runtime,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "or_map_u8_2d_fixed" => run(rounds, or_map_u8_2d_fixed, to_u8, to_u8, bits_u8, 127, 8192),
        "or_map_u8_batch" => run(rounds, or_map_u8_batch, to_u8, to_u8, bits_u8, 127, 8192),
        "or_map_u8_fixed" => run(rounds, or_map_u8_fixed, to_u8, to_u8, bits_u8, 127, 8192),
        "or_map_u8_u16_fixed" => run(
            rounds,
            or_map_u8_u16_fixed,
            to_u8,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "or_map_u8_u32_fixed" => run(
            rounds,
            or_map_u8_u32_fixed,
            to_u8,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "select_fold_f64_conditional_fixed" => run(
            rounds,
            select_fold_f64_conditional_fixed,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "select_fold_f64_conditional_runtime" => run(
            rounds,
            select_fold_f64_conditional_runtime,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "select_fold_u32_2d_conditional_fixed" => run(
            rounds,
            select_fold_u32_2d_conditional_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "select_fold_u32_reverse_conditional_fixed" => run(
            rounds,
            select_fold_u32_reverse_conditional_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "select_fold_u32_u64_conditional_fixed" => run(
            rounds,
            select_fold_u32_u64_conditional_fixed,
            to_u32,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "select_fold_u32_u8_conditional_runtime" => run(
            rounds,
            select_fold_u32_u8_conditional_runtime,
            to_u32,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "select_fold_u8_conditional_fixed" => run(
            rounds,
            select_fold_u8_conditional_fixed,
            to_u8,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "select_fold_u8_conditional_runtime" => run(
            rounds,
            select_fold_u8_conditional_runtime,
            to_u8,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "select_fold_u8_u32_conditional_fixed" => run(
            rounds,
            select_fold_u8_u32_conditional_fixed,
            to_u8,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "select_map_f32_conditional_fixed" => run(
            rounds,
            select_map_f32_conditional_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "select_map_f64_conditional_batch" => run(
            rounds,
            select_map_f64_conditional_batch,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "select_map_f64_conditional_fixed" => run(
            rounds,
            select_map_f64_conditional_fixed,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "select_map_f64_conditional_runtime" => run(
            rounds,
            select_map_f64_conditional_runtime,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "select_map_f64_stride2_conditional_fixed" => run(
            rounds,
            select_map_f64_stride2_conditional_fixed,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "select_map_u16_2d_conditional_fixed" => run(
            rounds,
            select_map_u16_2d_conditional_fixed,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "select_map_u16_u32_conditional_fixed" => run(
            rounds,
            select_map_u16_u32_conditional_fixed,
            to_u16,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "select_map_u16_u8_conditional_runtime" => run(
            rounds,
            select_map_u16_u8_conditional_runtime,
            to_u16,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "select_map_u32_stride4_conditional_fixed" => run(
            rounds,
            select_map_u32_stride4_conditional_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "select_map_u32_u16_conditional_fixed" => run(
            rounds,
            select_map_u32_u16_conditional_fixed,
            to_u32,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "select_map_u32_u16_conditional_runtime" => run(
            rounds,
            select_map_u32_u16_conditional_runtime,
            to_u32,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "select_map_u32_u8_conditional_fixed" => run(
            rounds,
            select_map_u32_u8_conditional_fixed,
            to_u32,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "select_map_u64_2d_conditional_fixed" => run(
            rounds,
            select_map_u64_2d_conditional_fixed,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "select_map_u64_u8_conditional_runtime" => run(
            rounds,
            select_map_u64_u8_conditional_runtime,
            to_u64,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "select_map_u8_conditional_runtime" => run(
            rounds,
            select_map_u8_conditional_runtime,
            to_u8,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "shl_map_u16_fixed" => run(
            rounds,
            shl_map_u16_fixed,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "shl_map_u16_stride4_fixed" => run(
            rounds,
            shl_map_u16_stride4_fixed,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "shl_map_u16_u32_fixed" => run(
            rounds,
            shl_map_u16_u32_fixed,
            to_u16,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "shl_map_u16_u8_runtime" => run(
            rounds,
            shl_map_u16_u8_runtime,
            to_u16,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "shl_map_u32_2d_fixed" => run(
            rounds,
            shl_map_u32_2d_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "shl_map_u32_stride2_fixed" => run(
            rounds,
            shl_map_u32_stride2_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "shl_map_u32_stride4_fixed" => run(
            rounds,
            shl_map_u32_stride4_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "shl_map_u32_u64_fixed" => run(
            rounds,
            shl_map_u32_u64_fixed,
            to_u32,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "shl_map_u64_fixed" => run(
            rounds,
            shl_map_u64_fixed,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "shl_map_u8_fixed" => run(rounds, shl_map_u8_fixed, to_u8, to_u8, bits_u8, 127, 8192),
        "shl_map_u8_u32_fixed" => run(
            rounds,
            shl_map_u8_u32_fixed,
            to_u8,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "sign_map_i16_i32_fixed" => run(
            rounds,
            sign_map_i16_i32_fixed,
            to_i16,
            to_i32,
            bits_i32,
            127,
            8192,
        ),
        "sign_map_i8_i16_fixed" => run(
            rounds,
            sign_map_i8_i16_fixed,
            to_i8,
            to_i16,
            bits_i16,
            127,
            8192,
        ),
        "sign_map_i8_i16_runtime" => run(
            rounds,
            sign_map_i8_i16_runtime,
            to_i8,
            to_i16,
            bits_i16,
            127,
            8192,
        ),
        "sign_map_i8_i16_stride3_conditional_fixed" => run(
            rounds,
            sign_map_i8_i16_stride3_conditional_fixed,
            to_i8,
            to_i16,
            bits_i16,
            127,
            8192,
        ),
        "sign_map_i8_i32_stride2_fixed" => run(
            rounds,
            sign_map_i8_i32_stride2_fixed,
            to_i8,
            to_i32,
            bits_i32,
            127,
            8192,
        ),
        "sign_map_i8_i32_stride2_runtime" => run(
            rounds,
            sign_map_i8_i32_stride2_runtime,
            to_i8,
            to_i32,
            bits_i32,
            127,
            8192,
        ),
        "sign_map_i8_i64_runtime" => run(
            rounds,
            sign_map_i8_i64_runtime,
            to_i8,
            to_i64,
            bits_i64,
            127,
            8192,
        ),
        "sub_fold_f32_fixed" => run(
            rounds,
            sub_fold_f32_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "sub_fold_f64_fixed" => run(
            rounds,
            sub_fold_f64_fixed,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "sub_fold_u16_fixed" => run(
            rounds,
            sub_fold_u16_fixed,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "sub_fold_u16_u32_2d_fixed" => run(
            rounds,
            sub_fold_u16_u32_2d_fixed,
            to_u16,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "sub_fold_u16_u32_stride4_fixed" => run(
            rounds,
            sub_fold_u16_u32_stride4_fixed,
            to_u16,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "sub_fold_u32_2d_fixed" => run(
            rounds,
            sub_fold_u32_2d_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "sub_fold_u32_conditional_runtime" => run(
            rounds,
            sub_fold_u32_conditional_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "sub_fold_u32_early_runtime" => run(
            rounds,
            sub_fold_u32_early_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "sub_fold_u32_fixed" => run(
            rounds,
            sub_fold_u32_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "sub_fold_u32_runtime" => run(
            rounds,
            sub_fold_u32_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "sub_fold_u32_stride2_runtime" => run(
            rounds,
            sub_fold_u32_stride2_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "sub_fold_u32_stride4_runtime" => run(
            rounds,
            sub_fold_u32_stride4_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "sub_fold_u64_2d_fixed" => run(
            rounds,
            sub_fold_u64_2d_fixed,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "sub_fold_u8_fixed" => run(rounds, sub_fold_u8_fixed, to_u8, to_u8, bits_u8, 127, 8192),
        "sub_fold_u8_u32_fixed" => run(
            rounds,
            sub_fold_u8_u32_fixed,
            to_u8,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "sub_map_f32_overlap_fixed" => run(
            rounds,
            sub_map_f32_overlap_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "sub_map_f32_stride2_fixed" => run(
            rounds,
            sub_map_f32_stride2_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "sub_map_f64_batch" => run(
            rounds,
            sub_map_f64_batch,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "sub_map_f64_stride2_fixed" => run(
            rounds,
            sub_map_f64_stride2_fixed,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "sub_map_u16_2d_fixed" => run(
            rounds,
            sub_map_u16_2d_fixed,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "sub_map_u16_early_runtime" => run(
            rounds,
            sub_map_u16_early_runtime,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "sub_map_u16_u8_fixed" => run(
            rounds,
            sub_map_u16_u8_fixed,
            to_u16,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "sub_map_u32_2d_fixed" => run(
            rounds,
            sub_map_u32_2d_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "sub_map_u32_early_runtime" => run(
            rounds,
            sub_map_u32_early_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "sub_map_u32_fixed" => run(
            rounds,
            sub_map_u32_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "sub_map_u32_overlap_conditional_fixed" => run(
            rounds,
            sub_map_u32_overlap_conditional_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "sub_map_u32_overlap_fixed" => run(
            rounds,
            sub_map_u32_overlap_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "sub_map_u32_runtime" => run(
            rounds,
            sub_map_u32_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "sub_map_u32_stride3_fixed" => run(
            rounds,
            sub_map_u32_stride3_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "sub_map_u32_u16_fixed" => run(
            rounds,
            sub_map_u32_u16_fixed,
            to_u32,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "sub_map_u32_u8_fixed" => run(
            rounds,
            sub_map_u32_u8_fixed,
            to_u32,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "sub_map_u8_2d_fixed" => run(
            rounds,
            sub_map_u8_2d_fixed,
            to_u8,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "sub_map_u8_early_runtime" => run(
            rounds,
            sub_map_u8_early_runtime,
            to_u8,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "sub_map_u8_u16_early_batch" => run(
            rounds,
            sub_map_u8_u16_early_batch,
            to_u8,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "sub_map_u8_u16_fixed" => run(
            rounds,
            sub_map_u8_u16_fixed,
            to_u8,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "sub_scan_u32_stride2_fixed" => run(
            rounds,
            sub_scan_u32_stride2_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "sub_scan_u32_u16_stride2_fixed" => run(
            rounds,
            sub_scan_u32_u16_stride2_fixed,
            to_u32,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "udiv_map_u16_batch" => run(
            rounds,
            udiv_map_u16_batch,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "xor_fold_u32_fixed" => run(
            rounds,
            xor_fold_u32_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "xor_fold_u32_u8_stride2_fixed" => run(
            rounds,
            xor_fold_u32_u8_stride2_fixed,
            to_u32,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "xor_map_u16_fixed" => run(
            rounds,
            xor_map_u16_fixed,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "xor_map_u32_batch" => run(
            rounds,
            xor_map_u32_batch,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "xor_map_u32_early_runtime" => run(
            rounds,
            xor_map_u32_early_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "xor_map_u32_fixed" => run(
            rounds,
            xor_map_u32_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "xor_map_u8_fixed" => run(rounds, xor_map_u8_fixed, to_u8, to_u8, bits_u8, 127, 8192),
        "xor_map_u8_overlap_runtime" => run(
            rounds,
            xor_map_u8_overlap_runtime,
            to_u8,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "xor_map_u8_u32_batch" => run(
            rounds,
            xor_map_u8_u32_batch,
            to_u8,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "xor_map_u8_u32_fixed" => run(
            rounds,
            xor_map_u8_u32_fixed,
            to_u8,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "zero_map_u16_u32_fixed" => run(
            rounds,
            zero_map_u16_u32_fixed,
            to_u16,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "zero_map_u16_u32_runtime" => run(
            rounds,
            zero_map_u16_u32_runtime,
            to_u16,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "zero_map_u16_u32_stride4_fixed" => run(
            rounds,
            zero_map_u16_u32_stride4_fixed,
            to_u16,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "zero_map_u16_u64_stride2_fixed" => run(
            rounds,
            zero_map_u16_u64_stride2_fixed,
            to_u16,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "zero_map_u8_u16_runtime" => run(
            rounds,
            zero_map_u8_u16_runtime,
            to_u8,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "zero_map_u8_u32_batch" => run(
            rounds,
            zero_map_u8_u32_batch,
            to_u8,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "zero_map_u8_u32_stride4_fixed" => run(
            rounds,
            zero_map_u8_u32_stride4_fixed,
            to_u8,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "add_fold_f32_batch" => run(
            rounds,
            add_fold_f32_batch,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "allset_fold_u16_u8_runtime" => run(
            rounds,
            allset_fold_u16_u8_runtime,
            to_u16,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "allset_fold_u32_u8_runtime" => run(
            rounds,
            allset_fold_u32_u8_runtime,
            to_u32,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "allset_fold_u64_u8_runtime" => run(
            rounds,
            allset_fold_u64_u8_runtime,
            to_u64,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "allset_fold_u8_runtime" => run(
            rounds,
            allset_fold_u8_runtime,
            to_u8,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "avg_map_i8_conditional_fixed" => run(
            rounds,
            avg_map_i8_conditional_fixed,
            to_i8,
            to_i8,
            bits_i8,
            127,
            8192,
        ),
        "avg_map_i8_fixed" => run(rounds, avg_map_i8_fixed, to_i8, to_i8, bits_i8, 127, 8192),
        "axpy_map_f32_fixed" => run(
            rounds,
            axpy_map_f32_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "biasavg_map_i8_fixed" => run(
            rounds,
            biasavg_map_i8_fixed,
            to_i8,
            to_i8,
            bits_i8,
            127,
            8192,
        ),
        "biasavg_map_u8_fixed" => run(
            rounds,
            biasavg_map_u8_fixed,
            to_u8,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "broadcast_fold_f64_runtime" => run(
            rounds,
            broadcast_fold_f64_runtime,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "broadcast_fold_u32_runtime" => run(
            rounds,
            broadcast_fold_u32_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            1024,
        ),
        "cadd_map_f32_stride2_fixed" => run(
            rounds,
            cadd_map_f32_stride2_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "cadd_map_f64_stride2_fixed" => run(
            rounds,
            cadd_map_f64_stride2_fixed,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "ceil_map_f32_fixed" => run(
            rounds,
            ceil_map_f32_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "ceil_map_f64_fixed" => run(
            rounds,
            ceil_map_f64_fixed,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "ceilavg_map_i8_fixed" => run(
            rounds,
            ceilavg_map_i8_fixed,
            to_i8,
            to_i8,
            bits_i8,
            127,
            8192,
        ),
        "ceilavg_map_u8_fixed" => run(
            rounds,
            ceilavg_map_u8_fixed,
            to_u8,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "ceilavg_map_u8_u16_conditional_fixed" => run(
            rounds,
            ceilavg_map_u8_u16_conditional_fixed,
            to_u8,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "cmla_map_f32_stride2_fixed" => run(
            rounds,
            cmla_map_f32_stride2_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "cmla_map_f64_stride2_fixed" => run(
            rounds,
            cmla_map_f64_stride2_fixed,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "cmls_map_f32_stride2_fixed" => run(
            rounds,
            cmls_map_f32_stride2_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "cmls_map_f64_stride2_fixed" => run(
            rounds,
            cmls_map_f64_stride2_fixed,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "cmul_map_f32_stride2_fixed" => run(
            rounds,
            cmul_map_f32_stride2_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "cmul_map_f64_stride2_fixed" => run(
            rounds,
            cmul_map_f64_stride2_fixed,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "convert_map_f32_f64_fixed" => run(
            rounds,
            convert_map_f32_f64_fixed,
            to_f32,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "convert_map_f32_i32_fixed" => run(
            rounds,
            convert_map_f32_i32_fixed,
            to_f32,
            to_i32,
            bits_i32,
            127,
            8192,
        ),
        "convert_map_f64_f32_fixed" => run(
            rounds,
            convert_map_f64_f32_fixed,
            to_f64,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "convert_map_f64_i32_fixed" => run(
            rounds,
            convert_map_f64_i32_fixed,
            to_f64,
            to_i32,
            bits_i32,
            127,
            8192,
        ),
        "convert_map_i16_f32_fixed" => run(
            rounds,
            convert_map_i16_f32_fixed,
            to_i16,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "convert_map_i32_f32_fixed" => run(
            rounds,
            convert_map_i32_f32_fixed,
            to_i32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "convert_map_i32_f64_fixed" => run(
            rounds,
            convert_map_i32_f64_fixed,
            to_i32,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "convert_map_u16_f32_fixed" => run(
            rounds,
            convert_map_u16_f32_fixed,
            to_u16,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "convert_map_u32_f32_stride2_fixed" => run(
            rounds,
            convert_map_u32_f32_stride2_fixed,
            to_u32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "convert_map_u8_f32_stride3_runtime" => run(
            rounds,
            convert_map_u8_f32_stride3_runtime,
            to_u8,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "ctpop_map_u32_batch" => run(
            rounds,
            ctpop_map_u32_batch,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "ctz_map_u32_fixed" => run(
            rounds,
            ctz_map_u32_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "ctz_map_u64_fixed" => run(
            rounds,
            ctz_map_u64_fixed,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "doti16viai16_fold_i16_i32_runtime" => paired(
            rounds,
            doti16viai16_fold_i16_i32_runtime,
            to_i16,
            to_i16,
            to_i32,
            bits_i32,
            127,
            8192,
        ),
        "doti16viai32_fold_i16_i32_runtime" => paired(
            rounds,
            doti16viai32_fold_i16_i32_runtime,
            to_i16,
            to_i16,
            to_i32,
            bits_i32,
            127,
            8192,
        ),
        "doti32viai32_fold_i16_i32_runtime" => paired(
            rounds,
            doti32viai32_fold_i16_i32_runtime,
            to_i16,
            to_i32,
            to_i32,
            bits_i32,
            127,
            8192,
        ),
        "doti8viai16_fold_i8_i16_runtime" => paired(
            rounds,
            doti8viai16_fold_i8_i16_runtime,
            to_i8,
            to_i8,
            to_i16,
            bits_i16,
            127,
            8192,
        ),
        "doti8viai16_fold_i8_i32_fixed" => paired(
            rounds,
            doti8viai16_fold_i8_i32_fixed,
            to_i8,
            to_i8,
            to_i32,
            bits_i32,
            127,
            8192,
        ),
        "doti8viai16_fold_i8_i32_runtime" => paired(
            rounds,
            doti8viai16_fold_i8_i32_runtime,
            to_i8,
            to_i8,
            to_i32,
            bits_i32,
            127,
            8192,
        ),
        "doti8viai16_fold_i8_u32_fixed" => paired(
            rounds,
            doti8viai16_fold_i8_u32_fixed,
            to_i8,
            to_i8,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "doti8viai16_fold_u8_i32_fixed" => paired(
            rounds,
            doti8viai16_fold_u8_i32_fixed,
            to_u8,
            to_i8,
            to_i32,
            bits_i32,
            127,
            8192,
        ),
        "doti8viai16_fold_u8_u32_fixed" => paired(
            rounds,
            doti8viai16_fold_u8_u32_fixed,
            to_u8,
            to_i8,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "doti8viai32_fold_i8_i32_runtime" => paired(
            rounds,
            doti8viai32_fold_i8_i32_runtime,
            to_i8,
            to_i8,
            to_i32,
            bits_i32,
            127,
            8192,
        ),
        "doti8viau16_fold_i8_i32_fixed" => paired(
            rounds,
            doti8viau16_fold_i8_i32_fixed,
            to_i8,
            to_i8,
            to_i32,
            bits_i32,
            127,
            8192,
        ),
        "doti8viau16_fold_i8_u32_fixed" => paired(
            rounds,
            doti8viau16_fold_i8_u32_fixed,
            to_i8,
            to_i8,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "doti8viau16_fold_u8_i32_fixed" => paired(
            rounds,
            doti8viau16_fold_u8_i32_fixed,
            to_u8,
            to_i8,
            to_i32,
            bits_i32,
            127,
            8192,
        ),
        "doti8viau16_fold_u8_u32_fixed" => paired(
            rounds,
            doti8viau16_fold_u8_u32_fixed,
            to_u8,
            to_i8,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "dotu16viai32_fold_i8_u64_fixed" => paired(
            rounds,
            dotu16viai32_fold_i8_u64_fixed,
            to_i8,
            to_u16,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "dotu16viai64_fold_i8_u64_fixed" => paired(
            rounds,
            dotu16viai64_fold_i8_u64_fixed,
            to_i8,
            to_u16,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "dotu16viau16_fold_u16_u32_runtime" => paired(
            rounds,
            dotu16viau16_fold_u16_u32_runtime,
            to_u16,
            to_u16,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "dotu16viau32_fold_i8_u64_fixed" => paired(
            rounds,
            dotu16viau32_fold_i8_u64_fixed,
            to_i8,
            to_u16,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "dotu16viau32_fold_u16_u32_runtime" => paired(
            rounds,
            dotu16viau32_fold_u16_u32_runtime,
            to_u16,
            to_u16,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "dotu8viai16_fold_i8_i32_fixed" => paired(
            rounds,
            dotu8viai16_fold_i8_i32_fixed,
            to_i8,
            to_u8,
            to_i32,
            bits_i32,
            127,
            8192,
        ),
        "dotu8viai16_fold_i8_u32_fixed" => paired(
            rounds,
            dotu8viai16_fold_i8_u32_fixed,
            to_i8,
            to_u8,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "dotu8viai16_fold_u8_i32_fixed" => paired(
            rounds,
            dotu8viai16_fold_u8_i32_fixed,
            to_u8,
            to_u8,
            to_i32,
            bits_i32,
            127,
            8192,
        ),
        "dotu8viai16_fold_u8_u32_fixed" => paired(
            rounds,
            dotu8viai16_fold_u8_u32_fixed,
            to_u8,
            to_u8,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "dotu8viai32_fold_i8_u32_fixed" => paired(
            rounds,
            dotu8viai32_fold_i8_u32_fixed,
            to_i8,
            to_u8,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "dotu8viai64_fold_i16_u64_fixed" => paired(
            rounds,
            dotu8viai64_fold_i16_u64_fixed,
            to_i16,
            to_u8,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "dotu8viau16_fold_i8_i32_fixed" => paired(
            rounds,
            dotu8viau16_fold_i8_i32_fixed,
            to_i8,
            to_u8,
            to_i32,
            bits_i32,
            127,
            8192,
        ),
        "dotu8viau16_fold_i8_u32_fixed" => paired(
            rounds,
            dotu8viau16_fold_i8_u32_fixed,
            to_i8,
            to_u8,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "dotu8viau16_fold_u8_i32_fixed" => paired(
            rounds,
            dotu8viau16_fold_u8_i32_fixed,
            to_u8,
            to_u8,
            to_i32,
            bits_i32,
            127,
            8192,
        ),
        "dotu8viau16_fold_u8_u16_runtime" => paired(
            rounds,
            dotu8viau16_fold_u8_u16_runtime,
            to_u8,
            to_u8,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "dotu8viau16_fold_u8_u32_fixed" => paired(
            rounds,
            dotu8viau16_fold_u8_u32_fixed,
            to_u8,
            to_u8,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "dotu8viau16_fold_u8_u32_runtime" => paired(
            rounds,
            dotu8viau16_fold_u8_u32_runtime,
            to_u8,
            to_u8,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "dotu8viau32_fold_i8_u32_fixed" => paired(
            rounds,
            dotu8viau32_fold_i8_u32_fixed,
            to_i8,
            to_u8,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "doubling_fold_u64_runtime" => run(
            rounds,
            doubling_fold_u64_runtime,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "equal_map_u8_conditional_fixed" => run(
            rounds,
            equal_map_u8_conditional_fixed,
            to_u8,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "even_map_f32_fixed" => run(
            rounds,
            even_map_f32_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "even_map_f64_fixed" => run(
            rounds,
            even_map_f64_fixed,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "field31_fold_u32_fixed" => run(
            rounds,
            field31_fold_u32_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "field4_fold_u32_fixed" => run(
            rounds,
            field4_fold_u32_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "field8_fold_u32_fixed" => run(
            rounds,
            field8_fold_u32_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "field9_fold_u32_fixed" => run(
            rounds,
            field9_fold_u32_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "floor_map_f32_fixed" => run(
            rounds,
            floor_map_f32_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "floor_map_f64_fixed" => run(
            rounds,
            floor_map_f64_fixed,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "halfdiff_map_i16_runtime" => run(
            rounds,
            halfdiff_map_i16_runtime,
            to_i16,
            to_i16,
            bits_i16,
            127,
            8192,
        ),
        "halve_map_i32_fixed" => run(
            rounds,
            halve_map_i32_fixed,
            to_i32,
            to_i32,
            bits_i32,
            127,
            8192,
        ),
        "indices_fold_u32_2d_fixed" => run(
            rounds,
            indices_fold_u32_2d_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            1024,
        ),
        "indices_fold_u32_fixed" => run(
            rounds,
            indices_fold_u32_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            1024,
        ),
        "indices_fold_u32_reverse_runtime" => run(
            rounds,
            indices_fold_u32_reverse_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            1024,
        ),
        "indices_scan_u32_2d_fixed" => run(
            rounds,
            indices_scan_u32_2d_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            1024,
        ),
        "last_fold_f32_u64_conditional_fixed" => run(
            rounds,
            last_fold_f32_u64_conditional_fixed,
            to_f32,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "last_fold_f64_u64_conditional_fixed" => run(
            rounds,
            last_fold_f64_u64_conditional_fixed,
            to_f64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "last_fold_u32_u64_conditional_fixed" => run(
            rounds,
            last_fold_u32_u64_conditional_fixed,
            to_u32,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "lceil_map_f64_i64_fixed" => run(
            rounds,
            lceil_map_f64_i64_fixed,
            to_f64,
            to_i64,
            bits_i64,
            127,
            8192,
        ),
        "less_map_f32_conditional_runtime" => run(
            rounds,
            less_map_f32_conditional_runtime,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "less_map_u32_conditional_batch" => run(
            rounds,
            less_map_u32_conditional_batch,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "less_map_u32_conditional_fixed" => run(
            rounds,
            less_map_u32_conditional_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "less_map_u32_u8_conditional_fixed" => run(
            rounds,
            less_map_u32_u8_conditional_fixed,
            to_u32,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "lfloor_map_f64_i64_fixed" => run(
            rounds,
            lfloor_map_f64_i64_fixed,
            to_f64,
            to_i64,
            bits_i64,
            127,
            8192,
        ),
        "madd_fold_f32_2d_fixed" => run(
            rounds,
            madd_fold_f32_2d_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "madd_fold_f32_batch" => run(
            rounds,
            madd_fold_f32_batch,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "madd_fold_i16_f32_runtime" => run(
            rounds,
            madd_fold_i16_f32_runtime,
            to_i16,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "max_fold_f32_2d_conditional_fixed" => run(
            rounds,
            max_fold_f32_2d_conditional_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "maxabs_fold_f32_conditional_fixed" => run(
            rounds,
            maxabs_fold_f32_conditional_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "maxabs_fold_f32_stride2_conditional_fixed" => run(
            rounds,
            maxabs_fold_f32_stride2_conditional_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "msub_map_f32_2d_fixed" => run(
            rounds,
            msub_map_f32_2d_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "msub_map_f64_2d_fixed" => run(
            rounds,
            msub_map_f64_2d_fixed,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "mul_map_u32_conditional_fixed" => run(
            rounds,
            mul_map_u32_conditional_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "mulhi_map_u64_fixed" => run(
            rounds,
            mulhi_map_u64_fixed,
            high_bits,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "neg_map_f64_fixed" => run(
            rounds,
            neg_map_f64_fixed,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "norm_fold_u16_u32_stride2_runtime" => run(
            rounds,
            norm_fold_u16_u32_stride2_runtime,
            to_u16,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "parity_fold_u16_u8_runtime" => run(
            rounds,
            parity_fold_u16_u8_runtime,
            to_u16,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "parity_fold_u32_u8_runtime" => run(
            rounds,
            parity_fold_u32_u8_runtime,
            to_u32,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "parity_fold_u64_u8_runtime" => run(
            rounds,
            parity_fold_u64_u8_runtime,
            to_u64,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "parity_fold_u8_runtime" => run(
            rounds,
            parity_fold_u8_runtime,
            to_u8,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "power_fold_u32_runtime" => run(
            rounds,
            power_fold_u32_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "ramp_map_f32_fixed" => run(
            rounds,
            ramp_map_f32_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "rem_map_i32_fixed" => run(
            rounds,
            rem_map_i32_fixed,
            to_i32,
            to_i32,
            bits_i32,
            127,
            8192,
        ),
        "remainder_fold_u32_runtime" => run(
            rounds,
            remainder_fold_u32_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "rotadd_map_f32_stride2_fixed" => run(
            rounds,
            rotadd_map_f32_stride2_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "rotadd_map_f64_stride2_fixed" => run(
            rounds,
            rotadd_map_f64_stride2_fixed,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "rotadd_map_i16_stride2_fixed" => run(
            rounds,
            rotadd_map_i16_stride2_fixed,
            to_i16,
            to_i16,
            bits_i16,
            127,
            8192,
        ),
        "rotadd_map_i32_stride2_fixed" => run(
            rounds,
            rotadd_map_i32_stride2_fixed,
            to_i32,
            to_i32,
            bits_i32,
            127,
            8192,
        ),
        "rotadd_map_i64_stride2_fixed" => run(
            rounds,
            rotadd_map_i64_stride2_fixed,
            to_i64,
            to_i64,
            bits_i64,
            127,
            8192,
        ),
        "rotadd_map_i8_stride2_fixed" => run(
            rounds,
            rotadd_map_i8_stride2_fixed,
            to_i8,
            to_i8,
            bits_i8,
            127,
            8192,
        ),
        "rotadd_map_u16_stride2_fixed" => run(
            rounds,
            rotadd_map_u16_stride2_fixed,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "rotadd_map_u32_stride2_fixed" => run(
            rounds,
            rotadd_map_u32_stride2_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "rotadd_map_u64_stride2_fixed" => run(
            rounds,
            rotadd_map_u64_stride2_fixed,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "rotadd_map_u8_stride2_fixed" => run(
            rounds,
            rotadd_map_u8_stride2_fixed,
            to_u8,
            to_u8,
            bits_u8,
            127,
            8192,
        ),
        "round_map_f32_fixed" => run(
            rounds,
            round_map_f32_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "round_map_f64_fixed" => run(
            rounds,
            round_map_f64_fixed,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "rounded_fold_f32_f64_runtime" => run(
            rounds,
            rounded_fold_f32_f64_runtime,
            to_f32,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "sad_fold_u8_u32_runtime" => run(
            rounds,
            sad_fold_u8_u32_runtime,
            to_u8,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "scale_fold_f32_fixed" => run(
            rounds,
            scale_fold_f32_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "select_map_u64_conditional_fixed" => run(
            rounds,
            select_map_u64_conditional_fixed,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "sincos_map_f32_fixed" => run(
            rounds,
            sincos_map_f32_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "sqrt_map_f64_fixed" => run(
            rounds,
            sqrt_map_f64_fixed,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "stencil_scan_f32_2d_fixed" => run(
            rounds,
            stencil_scan_f32_2d_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "sub_map_f32_fixed" => run(
            rounds,
            sub_map_f32_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "swap_map_u16_fixed" => run(
            rounds,
            swap_map_u16_fixed,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "swap_map_u16_runtime" => run(
            rounds,
            swap_map_u16_runtime,
            to_u16,
            to_u16,
            bits_u16,
            127,
            8192,
        ),
        "swap_map_u32_fixed" => run(
            rounds,
            swap_map_u32_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
            8192,
        ),
        "swap_map_u64_fixed" => run(
            rounds,
            swap_map_u64_fixed,
            to_u64,
            to_u64,
            bits_u64,
            127,
            8192,
        ),
        "trunc_map_f32_fixed" => run(
            rounds,
            trunc_map_f32_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
            8192,
        ),
        "trunc_map_f64_fixed" => run(
            rounds,
            trunc_map_f64_fixed,
            to_f64,
            to_f64,
            bits_f64,
            127,
            8192,
        ),
        "zigzag_fold_i32_conditional_runtime" => run(
            rounds,
            zigzag_fold_i32_conditional_runtime,
            to_i32,
            to_i32,
            bits_i32,
            127,
            8192,
        ),
        _ => std::process::exit(2),
    };
    println!("{}\t{}\t{:016x}", args[2], ps, h);
}
