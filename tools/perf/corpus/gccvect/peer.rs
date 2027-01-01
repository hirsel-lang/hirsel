use std::time::Instant;

fn next(s: u64) -> u64 {
    let a = s ^ (s << 13);
    let b = a ^ (a >> 7);
    b ^ (b << 17)
}

type Kernel<S, T> = fn(&[S], &[S], &[usize], &mut [T], usize) -> u64;

#[inline(never)]
fn run<S, T: Copy>(
    rounds: u64,
    kernel: Kernel<S, T>,
    input: fn(u64) -> S,
    initial: fn(u64) -> T,
    bits: fn(T) -> u64,
    marker: u64,
) -> (u64, u64) {
    let n = 8192usize;
    let mut a = Vec::with_capacity(n * 4);
    let mut b = Vec::with_capacity(n);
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
        b.push(input((seed >> 32) % 126 + 1));
        ix.push((37 * i) % n);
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
            .wrapping_add(v ^ bits(z[r as usize & 8191]));
    }
    let elapsed = start.elapsed().as_nanos() as u64;
    for x in z {
        h = h.wrapping_mul(31).wrapping_add(bits(x));
    }
    (elapsed * 1000 / (rounds * n as u64), h)
}

fn to_f32(x: u64) -> f32 {
    x as f32
}
fn bits_f32(x: f32) -> u64 {
    x.to_bits() as u64
}
fn to_f64(x: u64) -> f64 {
    x as f64
}
fn bits_f64(x: f64) -> u64 {
    x.to_bits() as u64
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
fn to_u64(x: u64) -> u64 {
    x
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
fn main() {
    let args: Vec<_> = std::env::args().collect();
    if args[1] == "list" {
        print!(
            "find_index_u32_u64_early_data\t6043\n\
add_map_u32_fixed\t15071\n\
add_map_u32_runtime\t15453\n\
find_index_u8_u64_early_data\t6043\n\
add_fold_u32_runtime\t64249\n\
copy_map_u32_runtime\t20345\n\
copy_map_u32_fixed\t20691\n\
add_fold_u32_fixed\t61035\n\
add_map_f32_fixed\t8537\n\
add_fold_f32_fixed\t2957\n\
find_index_u32_u64_sentinel_data\t15453\n\
find_index_u16_u64_early_data\t5841\n\
madd_fold_u8_u32_fixed\t5045\n\
add_map_u8_fixed\t122071\n\
select_fold_u32_conditional_runtime\t3913\n\
add_fold_f32_runtime\t2963\n\
madd_fold_u8_u32_runtime\t4751\n\
madd_map_f32_fixed\t12457\n\
add_map_u32_batch\t4097\n\
find_index_f32_u64_early_data\t3711\n\
add_map_u8_runtime\t122071\n\
select_fold_u64_conditional_runtime\t4029\n\
select_fold_u32_conditional_fixed\t4043\n\
find_index_u8_u64_sentinel_data\t61035\n\
add_fold_f64_fixed\t3015\n\
madd_map_f32_batch\t2603\n\
add_map_f64_fixed\t8139\n\
copy_map_u8_runtime\t93901\n\
madd_fold_f32_fixed\t3023\n\
madd_map_f64_batch\t2649\n\
copy_map_u8_fixed\t93901\n\
mul_map_f32_fixed\t8719\n\
add_map_u64_fixed\t7727\n\
select_fold_f32_conditional_runtime\t2269\n\
add_fold_u64_runtime\t22607\n\
madd_map_f64_fixed\t6635\n\
add_map_u32_stride2_fixed\t3925\n\
add_map_f32_batch\t2971\n\
add_map_u16_fixed\t64249\n\
mul_map_f32_runtime\t16063\n\
add_map_u32_conditional_fixed\t597\n\
find_index_u64_early_data\t4329\n\
max_fold_f32_conditional_runtime\t1501\n\
add_map_u32_conditional_runtime\t665\n\
madd_map_f32_conditional_fixed\t887\n\
add_map_u32_overlap_fixed\t2427\n\
add_map_f64_batch\t3549\n\
max_fold_u32_conditional_runtime\t2015\n\
copy_map_u64_fixed\t10523\n\
copy_map_u64_runtime\t10173\n\
add_fold_f64_runtime\t3029\n\
madd_map_f64_2d_fixed\t1745\n\
find_index_f64_u64_early_data\t3381\n\
add_map_u32_early_runtime\t3569\n\
copy_map_u32_conditional_runtime\t633\n\
madd_map_u32_fixed\t14707\n\
add_map_f32_overlap_fixed\t1501\n\
madd_fold_f32_runtime\t3045\n\
madd_fold_f64_fixed\t3045\n\
madd_map_f64_runtime\t6459\n\
copy_map_u32_batch\t7489\n\
madd_map_u32_batch\t3479\n\
madd_map_u32_runtime\t14031\n\
select_map_u32_conditional_runtime\t3099\n\
add_map_f32_runtime\t14887\n\
add_map_f64_runtime\t8193\n\
mul_map_f64_batch\t3655\n\
mul_map_f64_fixed\t7927\n\
madd_fold_u32_fixed\t4407\n\
max_fold_u32_conditional_fixed\t1923\n\
select_map_u32_conditional_fixed\t3667\n\
add_map_u64_runtime\t7629\n\
madd_map_f32_runtime\t13127\n\
madd_fold_f64_runtime\t2957\n\
madd_fold_u16_u32_runtime\t5549\n\
copy_map_u32_conditional_fixed\t1339\n\
min_fold_u32_conditional_runtime\t2963\n\
madd_fold_f64_2d_fixed\t2153\n\
mul_map_f64_runtime\t8193\n\
madd_fold_u16_u32_fixed\t5109\n\
add_map_u32_reverse_fixed\t3345\n\
mul_map_u32_batch\t4167\n\
mul_map_u32_runtime\t15853\n\
add_map_u64_batch\t4239\n\
min_fold_u64_conditional_runtime\t2985\n\
add_map_u8_u32_fixed\t5813\n\
copy_map_u8_batch\t11851\n\
add_fold_f32_2d_fixed\t2971\n\
madd_map_f32_overlap_fixed\t1091\n\
max_fold_f32_conditional_fixed\t1491\n\
min_fold_f32_conditional_runtime\t1507\n\
copy_map_f64_batch\t7677\n\
copy_map_u32_overlap_fixed\t45211\n\
copy_map_f32_batch\t7629\n\
add_fold_u16_u32_fixed\t5785\n\
add_map_u32_2d_fixed\t2287\n\
add_map_u32_overlap_runtime\t2325\n\
copy_map_u32_2d_runtime\t3889\n\
"
        );
        return;
    }
    let rounds: u64 = args[1].parse().unwrap();
    let (ps, h) = match &args[2][..] {
        "find_index_u32_u64_early_data" => run(
            rounds,
            find_index_u32_u64_early_data,
            to_u32,
            to_u64,
            bits_u64,
            127,
        ),
        "add_map_u32_fixed" => run(rounds, add_map_u32_fixed, to_u32, to_u32, bits_u32, 127),
        "add_map_u32_runtime" => run(rounds, add_map_u32_runtime, to_u32, to_u32, bits_u32, 127),
        "find_index_u8_u64_early_data" => run(
            rounds,
            find_index_u8_u64_early_data,
            to_u8,
            to_u64,
            bits_u64,
            127,
        ),
        "add_fold_u32_runtime" => run(rounds, add_fold_u32_runtime, to_u32, to_u32, bits_u32, 127),
        "copy_map_u32_runtime" => run(rounds, copy_map_u32_runtime, to_u32, to_u32, bits_u32, 127),
        "copy_map_u32_fixed" => run(rounds, copy_map_u32_fixed, to_u32, to_u32, bits_u32, 127),
        "add_fold_u32_fixed" => run(rounds, add_fold_u32_fixed, to_u32, to_u32, bits_u32, 127),
        "add_map_f32_fixed" => run(rounds, add_map_f32_fixed, to_f32, to_f32, bits_f32, 127),
        "add_fold_f32_fixed" => run(rounds, add_fold_f32_fixed, to_f32, to_f32, bits_f32, 127),
        "find_index_u32_u64_sentinel_data" => run(
            rounds,
            find_index_u32_u64_sentinel_data,
            to_u32,
            to_u64,
            bits_u64,
            0,
        ),
        "find_index_u16_u64_early_data" => run(
            rounds,
            find_index_u16_u64_early_data,
            to_u16,
            to_u64,
            bits_u64,
            127,
        ),
        "madd_fold_u8_u32_fixed" => {
            run(rounds, madd_fold_u8_u32_fixed, to_u8, to_u32, bits_u32, 127)
        }
        "add_map_u8_fixed" => run(rounds, add_map_u8_fixed, to_u8, to_u8, bits_u8, 127),
        "select_fold_u32_conditional_runtime" => run(
            rounds,
            select_fold_u32_conditional_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
        ),
        "add_fold_f32_runtime" => run(rounds, add_fold_f32_runtime, to_f32, to_f32, bits_f32, 127),
        "madd_fold_u8_u32_runtime" => run(
            rounds,
            madd_fold_u8_u32_runtime,
            to_u8,
            to_u32,
            bits_u32,
            127,
        ),
        "madd_map_f32_fixed" => run(rounds, madd_map_f32_fixed, to_f32, to_f32, bits_f32, 127),
        "add_map_u32_batch" => run(rounds, add_map_u32_batch, to_u32, to_u32, bits_u32, 127),
        "find_index_f32_u64_early_data" => run(
            rounds,
            find_index_f32_u64_early_data,
            to_f32,
            to_u64,
            bits_u64,
            127,
        ),
        "add_map_u8_runtime" => run(rounds, add_map_u8_runtime, to_u8, to_u8, bits_u8, 127),
        "select_fold_u64_conditional_runtime" => run(
            rounds,
            select_fold_u64_conditional_runtime,
            to_u64,
            to_u64,
            bits_u64,
            127,
        ),
        "select_fold_u32_conditional_fixed" => run(
            rounds,
            select_fold_u32_conditional_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
        ),
        "find_index_u8_u64_sentinel_data" => run(
            rounds,
            find_index_u8_u64_sentinel_data,
            to_u8,
            to_u64,
            bits_u64,
            0,
        ),
        "add_fold_f64_fixed" => run(rounds, add_fold_f64_fixed, to_f64, to_f64, bits_f64, 127),
        "madd_map_f32_batch" => run(rounds, madd_map_f32_batch, to_f32, to_f32, bits_f32, 127),
        "add_map_f64_fixed" => run(rounds, add_map_f64_fixed, to_f64, to_f64, bits_f64, 127),
        "copy_map_u8_runtime" => run(rounds, copy_map_u8_runtime, to_u8, to_u8, bits_u8, 127),
        "madd_fold_f32_fixed" => run(rounds, madd_fold_f32_fixed, to_f32, to_f32, bits_f32, 127),
        "madd_map_f64_batch" => run(rounds, madd_map_f64_batch, to_f64, to_f64, bits_f64, 127),
        "copy_map_u8_fixed" => run(rounds, copy_map_u8_fixed, to_u8, to_u8, bits_u8, 127),
        "mul_map_f32_fixed" => run(rounds, mul_map_f32_fixed, to_f32, to_f32, bits_f32, 127),
        "add_map_u64_fixed" => run(rounds, add_map_u64_fixed, to_u64, to_u64, bits_u64, 127),
        "select_fold_f32_conditional_runtime" => run(
            rounds,
            select_fold_f32_conditional_runtime,
            to_f32,
            to_f32,
            bits_f32,
            127,
        ),
        "add_fold_u64_runtime" => run(rounds, add_fold_u64_runtime, to_u64, to_u64, bits_u64, 127),
        "madd_map_f64_fixed" => run(rounds, madd_map_f64_fixed, to_f64, to_f64, bits_f64, 127),
        "add_map_u32_stride2_fixed" => run(
            rounds,
            add_map_u32_stride2_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
        ),
        "add_map_f32_batch" => run(rounds, add_map_f32_batch, to_f32, to_f32, bits_f32, 127),
        "add_map_u16_fixed" => run(rounds, add_map_u16_fixed, to_u16, to_u16, bits_u16, 127),
        "mul_map_f32_runtime" => run(rounds, mul_map_f32_runtime, to_f32, to_f32, bits_f32, 127),
        "add_map_u32_conditional_fixed" => run(
            rounds,
            add_map_u32_conditional_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
        ),
        "find_index_u64_early_data" => run(
            rounds,
            find_index_u64_early_data,
            to_u64,
            to_u64,
            bits_u64,
            127,
        ),
        "max_fold_f32_conditional_runtime" => run(
            rounds,
            max_fold_f32_conditional_runtime,
            to_f32,
            to_f32,
            bits_f32,
            127,
        ),
        "add_map_u32_conditional_runtime" => run(
            rounds,
            add_map_u32_conditional_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
        ),
        "madd_map_f32_conditional_fixed" => run(
            rounds,
            madd_map_f32_conditional_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
        ),
        "add_map_u32_overlap_fixed" => run(
            rounds,
            add_map_u32_overlap_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
        ),
        "add_map_f64_batch" => run(rounds, add_map_f64_batch, to_f64, to_f64, bits_f64, 127),
        "max_fold_u32_conditional_runtime" => run(
            rounds,
            max_fold_u32_conditional_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
        ),
        "copy_map_u64_fixed" => run(rounds, copy_map_u64_fixed, to_u64, to_u64, bits_u64, 127),
        "copy_map_u64_runtime" => run(rounds, copy_map_u64_runtime, to_u64, to_u64, bits_u64, 127),
        "add_fold_f64_runtime" => run(rounds, add_fold_f64_runtime, to_f64, to_f64, bits_f64, 127),
        "madd_map_f64_2d_fixed" => {
            run(rounds, madd_map_f64_2d_fixed, to_f64, to_f64, bits_f64, 127)
        }
        "find_index_f64_u64_early_data" => run(
            rounds,
            find_index_f64_u64_early_data,
            to_f64,
            to_u64,
            bits_u64,
            127,
        ),
        "add_map_u32_early_runtime" => run(
            rounds,
            add_map_u32_early_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
        ),
        "copy_map_u32_conditional_runtime" => run(
            rounds,
            copy_map_u32_conditional_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
        ),
        "madd_map_u32_fixed" => run(rounds, madd_map_u32_fixed, to_u32, to_u32, bits_u32, 127),
        "add_map_f32_overlap_fixed" => run(
            rounds,
            add_map_f32_overlap_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
        ),
        "madd_fold_f32_runtime" => {
            run(rounds, madd_fold_f32_runtime, to_f32, to_f32, bits_f32, 127)
        }
        "madd_fold_f64_fixed" => run(rounds, madd_fold_f64_fixed, to_f64, to_f64, bits_f64, 127),
        "madd_map_f64_runtime" => run(rounds, madd_map_f64_runtime, to_f64, to_f64, bits_f64, 127),
        "copy_map_u32_batch" => run(rounds, copy_map_u32_batch, to_u32, to_u32, bits_u32, 127),
        "madd_map_u32_batch" => run(rounds, madd_map_u32_batch, to_u32, to_u32, bits_u32, 127),
        "madd_map_u32_runtime" => run(rounds, madd_map_u32_runtime, to_u32, to_u32, bits_u32, 127),
        "select_map_u32_conditional_runtime" => run(
            rounds,
            select_map_u32_conditional_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
        ),
        "add_map_f32_runtime" => run(rounds, add_map_f32_runtime, to_f32, to_f32, bits_f32, 127),
        "add_map_f64_runtime" => run(rounds, add_map_f64_runtime, to_f64, to_f64, bits_f64, 127),
        "mul_map_f64_batch" => run(rounds, mul_map_f64_batch, to_f64, to_f64, bits_f64, 127),
        "mul_map_f64_fixed" => run(rounds, mul_map_f64_fixed, to_f64, to_f64, bits_f64, 127),
        "madd_fold_u32_fixed" => run(rounds, madd_fold_u32_fixed, to_u32, to_u32, bits_u32, 127),
        "max_fold_u32_conditional_fixed" => run(
            rounds,
            max_fold_u32_conditional_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
        ),
        "select_map_u32_conditional_fixed" => run(
            rounds,
            select_map_u32_conditional_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
        ),
        "add_map_u64_runtime" => run(rounds, add_map_u64_runtime, to_u64, to_u64, bits_u64, 127),
        "madd_map_f32_runtime" => run(rounds, madd_map_f32_runtime, to_f32, to_f32, bits_f32, 127),
        "madd_fold_f64_runtime" => {
            run(rounds, madd_fold_f64_runtime, to_f64, to_f64, bits_f64, 127)
        }
        "madd_fold_u16_u32_runtime" => run(
            rounds,
            madd_fold_u16_u32_runtime,
            to_u16,
            to_u32,
            bits_u32,
            127,
        ),
        "copy_map_u32_conditional_fixed" => run(
            rounds,
            copy_map_u32_conditional_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
        ),
        "min_fold_u32_conditional_runtime" => run(
            rounds,
            min_fold_u32_conditional_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
        ),
        "madd_fold_f64_2d_fixed" => run(
            rounds,
            madd_fold_f64_2d_fixed,
            to_f64,
            to_f64,
            bits_f64,
            127,
        ),
        "mul_map_f64_runtime" => run(rounds, mul_map_f64_runtime, to_f64, to_f64, bits_f64, 127),
        "madd_fold_u16_u32_fixed" => run(
            rounds,
            madd_fold_u16_u32_fixed,
            to_u16,
            to_u32,
            bits_u32,
            127,
        ),
        "add_map_u32_reverse_fixed" => run(
            rounds,
            add_map_u32_reverse_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
        ),
        "mul_map_u32_batch" => run(rounds, mul_map_u32_batch, to_u32, to_u32, bits_u32, 127),
        "mul_map_u32_runtime" => run(rounds, mul_map_u32_runtime, to_u32, to_u32, bits_u32, 127),
        "add_map_u64_batch" => run(rounds, add_map_u64_batch, to_u64, to_u64, bits_u64, 127),
        "min_fold_u64_conditional_runtime" => run(
            rounds,
            min_fold_u64_conditional_runtime,
            to_u64,
            to_u64,
            bits_u64,
            127,
        ),
        "add_map_u8_u32_fixed" => run(rounds, add_map_u8_u32_fixed, to_u8, to_u32, bits_u32, 127),
        "copy_map_u8_batch" => run(rounds, copy_map_u8_batch, to_u8, to_u8, bits_u8, 127),
        "add_fold_f32_2d_fixed" => {
            run(rounds, add_fold_f32_2d_fixed, to_f32, to_f32, bits_f32, 127)
        }
        "madd_map_f32_overlap_fixed" => run(
            rounds,
            madd_map_f32_overlap_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
        ),
        "max_fold_f32_conditional_fixed" => run(
            rounds,
            max_fold_f32_conditional_fixed,
            to_f32,
            to_f32,
            bits_f32,
            127,
        ),
        "min_fold_f32_conditional_runtime" => run(
            rounds,
            min_fold_f32_conditional_runtime,
            to_f32,
            to_f32,
            bits_f32,
            127,
        ),
        "copy_map_f64_batch" => run(rounds, copy_map_f64_batch, to_f64, to_f64, bits_f64, 127),
        "copy_map_u32_overlap_fixed" => run(
            rounds,
            copy_map_u32_overlap_fixed,
            to_u32,
            to_u32,
            bits_u32,
            127,
        ),
        "copy_map_f32_batch" => run(rounds, copy_map_f32_batch, to_f32, to_f32, bits_f32, 127),
        "add_fold_u16_u32_fixed" => run(
            rounds,
            add_fold_u16_u32_fixed,
            to_u16,
            to_u32,
            bits_u32,
            127,
        ),
        "add_map_u32_2d_fixed" => run(rounds, add_map_u32_2d_fixed, to_u32, to_u32, bits_u32, 127),
        "add_map_u32_overlap_runtime" => run(
            rounds,
            add_map_u32_overlap_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
        ),
        "copy_map_u32_2d_runtime" => run(
            rounds,
            copy_map_u32_2d_runtime,
            to_u32,
            to_u32,
            bits_u32,
            127,
        ),
        _ => std::process::exit(2),
    };
    println!("{}\t{}\t{:016x}", args[2], ps, h);
}
