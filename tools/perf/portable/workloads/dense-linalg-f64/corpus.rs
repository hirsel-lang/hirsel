use std::fs;

struct SplitMix64(u64);
impl SplitMix64 {
    fn sample(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        ((z ^ (z >> 31)) >> 11) as f64 * (1.0 / 4503599627370496.0) - 1.0
    }

    fn matrix(&mut self, m: usize, n: usize, dominant: bool) -> Vec<f64> {
        (0..m * n)
            .map(|i| {
                self.sample()
                    + if dominant && i / n == i % n {
                        n as f64
                    } else {
                        0.0
                    }
            })
            .collect()
    }
}

pub const MUL: usize = 0;
pub const LU: usize = 1;
pub const CHOL: usize = 2;
pub const QR: usize = 3;
pub const GEMV: usize = 4;
pub const TRANSPOSE: usize = 5;

fn units(op: usize, m: usize, n: usize, w: usize) -> usize {
    let tri = n * (n - 1) / 2;
    match op {
        MUL => m * n * w,
        LU => (0..n).map(|k| k * k).sum::<usize>() + 2 * tri * w,
        CHOL => (0..n).map(|k| k * (k + 1) / 2).sum::<usize>() + 2 * tri * w,
        QR => {
            (0..n)
                .map(|k| (2 * (m - k) - 1) * (n - k - 1 + w))
                .sum::<usize>()
                + tri * w
        }
        GEMV | TRANSPOSE => m * n,
        _ => unreachable!(),
    }
}

fn save(row: &str, op: usize, m: usize, n: usize, w: usize, a: &[f64], b: &[f64]) {
    let mut raw = Vec::new();
    for x in [op, m, n, w, units(op, m, n, w)] {
        raw.extend((x as u64).to_le_bytes());
    }
    for x in a.iter().chain(b) {
        raw.extend(x.to_le_bytes());
    }
    fs::write(format!("{row}.bin"), raw).unwrap();
    println!("{row}");
}

pub fn generate() {
    let mut rng = SplitMix64(0x4c494e41);
    for n in [32, 64, 128, 251, 256, 512] {
        let a = rng.matrix(n, n, true);
        save(
            &format!("mul-{n}"),
            MUL,
            n,
            n,
            n,
            &a,
            &rng.matrix(n, n, true),
        );
        let b = rng.matrix(n, 1, false);
        save(&format!("lu-{n}"), LU, n, n, 1, &a, &b);
        if n == 251 {
            continue;
        }
        if n == 256 {
            save("lu-256-rhs32", LU, n, n, 32, &a, &rng.matrix(n, 32, false));
        }
        if n == 512 {
            save("gemv-512", GEMV, n, n, 1, &a, &b);
            save("transpose-512", TRANSPOSE, n, n, 0, &a, &[]);
            save("qr-512x128", QR, n, 128, 1, &rng.matrix(n, 128, false), &b);
        }
        let q = rng.matrix(n, n, false);
        save(&format!("qr-{n}"), QR, n, n, 1, &q, &b);
        let mut gram = vec![0.0; n * n];
        for row in q.chunks_exact(n) {
            for (i, &x) in row.iter().enumerate() {
                for (e, y) in gram[i * n..(i + 1) * n].iter_mut().zip(row) {
                    *e += x * y;
                }
            }
        }
        for i in 0..n {
            gram[i * n + i] += n as f64;
        }
        save(&format!("chol-{n}"), CHOL, n, n, 1, &gram, &b);
    }
    for k in 0..8 {
        for (op, name, d) in [(LU, "singular", 0.0), (CHOL, "indefinite", -1.0)] {
            let mut a = vec![0.0; 32 * 32];
            for i in 0..32 {
                a[33 * i] = if i == k { d } else { 1.0 };
            }
            save(&format!("{name}-{k}"), op, 32, 32, 0, &a, &[]);
        }
    }
}
