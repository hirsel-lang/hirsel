use super::corpus::*;

#[derive(Clone, Copy, Default)]
struct Dd(f64, f64);
impl Dd {
    fn add(self, x: f64) -> Self {
        let hi = self.0 + x;
        let v = hi - self.0;
        let lo = ((self.0 - (hi - v)) + (x - v)) + self.1;
        let s = hi + lo;
        Self(s, lo - (s - hi))
    }
    fn mac(self, x: f64, y: f64) -> Self {
        let p = x * y;
        self.add(p).add(x.mul_add(y, -p))
    }
    fn square(self) -> f64 {
        (self.0 + self.1).powi(2)
    }
}

fn norm(v: &[f64]) -> f64 {
    v.iter().map(|x| x * x).sum::<f64>().sqrt()
}

pub fn check(
    row: &str,
    op: usize,
    m: usize,
    n: usize,
    w: usize,
    a: &[f64],
    b: &[f64],
    x: &[f64],
) -> f64 {
    assert!(x.iter().all(|x| x.is_finite()), "{row}: nonfinite output");
    if op == TRANSPOSE {
        assert_eq!(x.len(), m * n);
        for i in 0..m {
            for j in 0..n {
                assert_eq!(x[j * m + i].to_bits(), a[i * n + j].to_bits());
            }
        }
        return 0.0;
    }
    if w == 0 {
        assert_eq!(
            x,
            [row.split_once('-').unwrap().1.parse::<usize>().unwrap() as f64]
        );
        return 0.0;
    }
    let product = matches!(op, MUL | GEMV);
    let (rhs, target) = if product { (b, x) } else { (x, b) };
    assert_eq!(rhs.len(), n * w);
    assert_eq!(target.len(), m * w);
    let mut residual = vec![Dd::default(); m * w];
    for i in 0..m {
        for k in 0..n {
            for j in 0..w {
                let r = &mut residual[i * w + j];
                *r = r.mac(a[i * n + k], rhs[k * w + j]);
            }
        }
    }
    let scale = if product {
        residual.iter().map(|v| v.square()).sum::<f64>().sqrt()
    } else {
        norm(a) * norm(x) + norm(b)
    };
    for (r, t) in residual.iter_mut().zip(target) {
        *r = r.add(-t);
    }
    let backward = residual.iter().map(|v| v.square()).sum::<f64>().sqrt() / scale;
    let err = if op == QR {
        let mut normal = 0.0;
        for k in 0..n {
            let mut s = Dd::default();
            for i in 0..m {
                s = s
                    .mac(a[i * n + k], residual[i].0)
                    .mac(a[i * n + k], residual[i].1);
            }
            normal += s.square();
        }
        let stationarity = normal.sqrt() / (norm(a).powi(2) * norm(x));
        assert!(stationarity <= 1e-11);
        if n == m {
            backward.max(stationarity)
        } else {
            stationarity
        }
    } else {
        backward
    };
    let scaled = err / (n as f64 * f64::EPSILON);
    assert!(
        scaled <= 1.0 && err <= 1e-12,
        "{row}: scaled error {scaled:e}"
    );
    scaled
}
