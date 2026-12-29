mod corpus;
use realfft::RealFftPlanner;
use rustfft::{num_complex::Complex64 as C, FftPlanner, FftPlannerAvx};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use std::time::Instant;

fn toggle(args: &[String], command: &[u8]) {
    if args.len() == 7 && Path::new(&args[5]).exists() {
        File::options()
            .write(true)
            .open(&args[5])
            .unwrap()
            .write_all(command)
            .unwrap();
        let mut ack = [0; 5];
        File::open(&args[6]).unwrap().read_exact(&mut ack).unwrap();
        assert_eq!(&ack, b"ack\n\0");
    }
}

fn unpack(bytes: &[u8]) -> Vec<f64> {
    bytes
        .chunks_exact(8)
        .map(|w| f64::from_le_bytes(w.try_into().unwrap()))
        .collect()
}

fn energy(xs: &[C]) -> f64 {
    xs.iter().map(|x| x.norm_sqr()).sum()
}

fn compare(got: &[C], want: &[C]) {
    assert_eq!(got.len(), want.len());
    let mut max = 0.0f64;
    let mut sum = 0.0;
    for (x, y) in got.iter().zip(want) {
        let d = (*x - *y).norm_sqr();
        max = max.max(d);
        sum += d;
    }
    let peak = want.iter().map(|x| x.norm_sqr()).fold(0.0, f64::max);
    let rel = (sum / energy(want)).sqrt();
    let inf = (max / peak).sqrt();
    assert!(
        rel <= 5e-14 && inf <= 5e-14,
        "FFT mismatch L2={rel:e} Linf={inf:e}"
    );
}

fn main() {
    let a: Vec<_> = std::env::args().collect();
    if a[1] == "generate" {
        return corpus::generate();
    }
    let folder = Path::new(&a[1]);
    let (op, size) = a[2].split_once('-').unwrap();
    let n: usize = size.parse().unwrap();
    let rounds: usize = a[3].parse().unwrap();
    let raw = unpack(&fs::read(folder.join(format!("{n}.bin"))).unwrap());
    assert_eq!(raw.len(), corpus::BATCH * n * 2);
    let half = n / 2 + 1;
    let scale = 1.0 / n as f64;
    let mut inputs = Vec::new();
    for x in raw.chunks_exact(2 * n) {
        let mut v: Vec<_> = (0..n).map(|j| C::new(x[j], x[j + n])).collect();
        if op == "irfft" {
            v.truncate(half);
            v[0].im = 0.0;
            if n % 2 == 0 {
                v[n / 2].im = 0.0;
            }
        }
        inputs.push(v);
    }
    assert!(FftPlannerAvx::<f64>::new().is_ok());
    let mut cp = FftPlanner::<f64>::new();
    let mut rp = RealFftPlanner::<f64>::new();
    let start = Instant::now();
    let complex = match op {
        "forward" => Some(cp.plan_fft_forward(n)),
        "inverse" => Some(cp.plan_fft_inverse(n)),
        "rfft" | "irfft" => None,
        _ => panic!("unknown transform"),
    };
    let real = (op == "rfft").then(|| rp.plan_fft_forward(n));
    let inv = (op == "irfft").then(|| rp.plan_fft_inverse(n));
    let plan_ns = start.elapsed().as_nanos();
    let mut scratch = vec![
        C::default();
        complex.as_ref().map_or(0, |p| p.get_inplace_scratch_len())
            + real.as_ref().map_or(0, |p| p.get_scratch_len())
            + inv.as_ref().map_or(0, |p| p.get_scratch_len())
    ];
    let mut y = vec![vec![C::default(); if complex.is_some() { n } else { half }]; corpus::BATCH];
    let mut x = vec![vec![0.0; n]; corpus::BATCH];
    let units = n * corpus::BATCH * rounds.max(1);
    toggle(&a, b"enable\n");
    let start = Instant::now();
    for _ in 0..rounds.max(1) {
        for b in 0..corpus::BATCH {
            if let Some(p) = &complex {
                y[b].copy_from_slice(&inputs[b]);
                p.process_with_scratch(&mut y[b], &mut scratch);
                if op == "inverse" {
                    for z in &mut y[b] {
                        *z *= scale;
                    }
                }
            } else if let Some(p) = &real {
                x[b].copy_from_slice(&raw[2 * b * n..2 * b * n + n]);
                p.process_with_scratch(&mut x[b], &mut y[b], &mut scratch)
                    .unwrap();
            } else {
                y[b].copy_from_slice(&inputs[b]);
                inv.as_ref()
                    .unwrap()
                    .process_with_scratch(&mut y[b], &mut x[b], &mut scratch)
                    .unwrap();
                for z in &mut x[b] {
                    *z *= scale;
                }
            }
        }
    }
    let kernel_ns = start.elapsed().as_nanos();
    toggle(&a, b"disable\n");
    let mut bytes = vec![];
    let mut guard = 0u64;
    let quant = if matches!(op, "inverse" | "irfft") {
        65536.0
    } else {
        65536.0 * scale
    };
    for b in 0..corpus::BATCH {
        let result = if op == "irfft" {
            x[b].iter().map(|&r| C::new(r, 0.0)).collect()
        } else {
            y[b].clone()
        };
        for z in &result {
            for value in [z.re, z.im] {
                assert!(value.is_finite());
                bytes.extend(value.to_le_bytes());
                guard = guard
                    .wrapping_mul(31)
                    .wrapping_add((value * quant + 1048576.375) as u64);
            }
        }
    }
    if rounds == 0 {
        let h = fs::read(folder.join("hirsel.out")).unwrap();
        assert_eq!(h.len(), bytes.len());
        let h = unpack(&h);
        let got: Vec<_> = h.chunks_exact(2).map(|v| C::new(v[0], v[1])).collect();
        let data = unpack(&bytes);
        let want: Vec<_> = data.chunks_exact(2).map(|v| C::new(v[0], v[1])).collect();
        let count = if op == "rfft" { half } else { n };
        for (b, (z, w)) in got
            .chunks_exact(count)
            .zip(want.chunks_exact(count))
            .enumerate()
        {
            compare(z, w);
            if op == "forward" || op == "rfft" {
                let mut spectrum = z.to_vec();
                if op == "rfft" {
                    assert!(z[0].im == 0.0 && (n % 2 != 0 || z[n / 2].im == 0.0));
                    spectrum.extend((half..n).map(|j| z[n - j].conj()));
                    for t in &mut inputs[b] {
                        t.im = 0.0;
                    }
                }
                assert!((energy(&spectrum) * scale / energy(&inputs[b]) - 1.0).abs() < 1e-12);
                cp.plan_fft_inverse(n).process(&mut spectrum);
                for t in &mut spectrum {
                    *t *= scale;
                }
                compare(&spectrum, &inputs[b]);
            }
        }
        fs::write(folder.join("peer.out"), &bytes).unwrap();
        eprintln!(
            "{} AVX+FMA complex length {} plan_ns={plan_ns}",
            a[2],
            if real.is_some() || inv.is_some() {
                if n % 2 == 0 {
                    n / 2
                } else {
                    n
                }
            } else {
                n
            }
        );
    }
    println!(
        "{{\"units\":{units},\"bytes\":{},\"guard\":\"{guard:016x}\",\"kernel_ns\":{kernel_ns}}}",
        bytes.len()
    );
}
