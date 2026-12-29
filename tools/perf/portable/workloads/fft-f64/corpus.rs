use std::f64::consts::TAU;

pub const BATCH: usize = 8;

fn noise(seed: &mut u64) -> f64 {
    *seed = seed.wrapping_add(0x9e3779b97f4a7c15);
    let mut z = *seed;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 52) as f64 - 1.0
}

// Reduce to a quadrant and use a fixed evaluation order independent of libm.
fn wave(j: usize, n: usize) -> f64 {
    let k = 4 * (j % n);
    let x = k.min(4 * n - k).abs_diff(n) as f64 * (TAU / 4.0) / n as f64;
    let mut c = 1.0;
    for m in (1..=12).rev() {
        c = 1.0 - x * x * c / ((2 * m - 1) * (2 * m)) as f64;
    }
    if k < 2 * n {
        c
    } else {
        -c
    }
}

pub fn generate() {
    let mut state = 0x46465436;
    for n in [
        256, 1024, 4096, 16384, 65536, 1536, 4800, 12000, 997, 4093, 16381,
    ] {
        let mut bytes = Vec::new();
        for b in 0..BATCH {
            for part in 0..2 {
                for j in 0..n {
                    let k = j + part * 19;
                    let x = match b {
                        0 | 1 => {
                            wave((b + 3) * k, n) + 0.25 * wave(97 * k, n) + 0.5 * wave(13 * k, n)
                        }
                        2 => (j == n / (3 + part)) as u8 as f64,
                        3 => wave(k * k, 2 * n),
                        _ => noise(&mut state),
                    };
                    bytes.extend(x.to_le_bytes());
                }
            }
        }
        std::fs::write(format!("{n}.bin"), bytes).unwrap();
    }
}
