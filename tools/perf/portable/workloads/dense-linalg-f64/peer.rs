mod corpus;
mod oracle;
use corpus::*;
use faer::{
    dyn_stack::{MemBuffer, MemStack, StackReq},
    linalg::{cholesky::llt, lu::partial_pivoting as lu, matmul::matmul, qr::no_pivoting as qr},
    Accum, Mat, Par,
};
use std::fs::{self, File};
use std::hint::black_box;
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

fn main() {
    let args: Vec<_> = std::env::args().collect();
    if args[1] == "generate" {
        return generate();
    }
    assert!(
        is_x86_feature_detected!("avx2")
            && is_x86_feature_detected!("fma")
            && !is_x86_feature_detected!("avx512f")
    );
    assert!(matches!(pulp::x86::Arch::new(), pulp::x86::Arch::V3(_)));
    let threads = || fs::read_dir("/proc/self/task").unwrap().count();
    assert_eq!(threads(), 1);
    let dir = Path::new(&args[1]);
    let row = &args[2];
    let rounds: usize = args[3].parse().unwrap();
    let raw = fs::read(dir.join(format!("{row}.bin"))).unwrap();
    let [op, m, n, w, count]: [usize; 5] = std::array::from_fn(|i| {
        u64::from_le_bytes(raw[i * 8..i * 8 + 8].try_into().unwrap()) as usize
    });
    let input = unpack(&raw[40..]);
    let (a, b) = input.split_at(m * n);
    assert_eq!(b.len(), m * w);
    let left = if op == MUL {
        Mat::from_fn(n, m, |i, j| a[j * n + i])
    } else {
        Mat::from_fn(m, n, |i, j| a[i * n + j])
    };
    let right = if op == MUL {
        Mat::from_fn(w, n, |i, j| b[j * w + i])
    } else {
        Mat::from_fn(m, w, |i, j| b[i * w + j])
    };
    let mut out = if op == TRANSPOSE {
        Mat::zeros(n, m)
    } else {
        Mat::zeros(m, w)
    };
    let par = Par::Seq;
    let block = qr::factor::recommended_block_size::<f64>(m, n);
    let mut coeff = Mat::zeros(block, n);
    let (mut p, mut inv) = (vec![0usize; n], vec![0usize; n]);
    let req = match op {
        LU => StackReq::any_of(&[
            lu::factor::lu_in_place_scratch::<usize, f64>(n, n, par, Default::default()),
            lu::solve::solve_in_place_scratch::<usize, f64>(n, w, par),
        ]),
        CHOL => StackReq::any_of(&[
            llt::factor::cholesky_in_place_scratch::<f64>(n, par, Default::default()),
            llt::solve::solve_in_place_scratch::<f64>(n, w, par),
        ]),
        QR => StackReq::any_of(&[
            qr::factor::qr_in_place_scratch::<f64>(m, n, block, par, Default::default()),
            qr::solve::solve_lstsq_in_place_scratch::<f64>(m, n, block, w, par),
        ]),
        _ => StackReq::EMPTY,
    };
    let mut mem = MemBuffer::new(req);
    let stack = MemStack::new(&mut mem);
    let mut refusal = None;
    let reps = rounds.max(1);
    toggle(&args, b"enable\n");
    let start = Instant::now();
    for _ in 0..reps {
        match op {
            MUL => matmul(
                out.as_mut(),
                Accum::Replace,
                right.as_ref(),
                left.as_ref(),
                1.0,
                par,
            ),
            GEMV => matmul(
                out.as_mut(),
                Accum::Replace,
                left.as_ref(),
                right.as_ref(),
                1.0,
                par,
            ),
            TRANSPOSE => out.as_mut().copy_from(left.transpose()),
            _ => {
                let mut f = left.clone();
                out = right.clone();
                match op {
                    LU => {
                        let (_, perm) = lu::factor::lu_in_place(
                            f.as_mut(),
                            &mut p,
                            &mut inv,
                            par,
                            stack,
                            Default::default(),
                        );
                        if w == 0 {
                            refusal = (0..n).find(|&i| f[(i, i)] == 0.0 || !f[(i, i)].is_finite());
                        } else {
                            lu::solve::solve_in_place(
                                f.as_ref(),
                                f.as_ref(),
                                perm,
                                out.as_mut(),
                                par,
                                stack,
                            );
                        }
                    }
                    CHOL => match llt::factor::cholesky_in_place(
                        f.as_mut(),
                        Default::default(),
                        par,
                        stack,
                        Default::default(),
                    ) {
                        Ok(_) => llt::solve::solve_in_place(f.as_ref(), out.as_mut(), par, stack),
                        Err(llt::factor::LltError::NonPositivePivot { index }) => {
                            refusal = Some(index)
                        }
                    },
                    QR => {
                        qr::factor::qr_in_place(
                            f.as_mut(),
                            coeff.as_mut(),
                            par,
                            stack,
                            Default::default(),
                        );
                        qr::solve::solve_lstsq_in_place(
                            f.as_ref(),
                            coeff.as_ref(),
                            f.as_ref(),
                            out.as_mut(),
                            par,
                            stack,
                        );
                    }
                    _ => unreachable!(),
                }
            }
        }
        black_box(&out);
    }
    let kernel_ns = start.elapsed().as_nanos();
    toggle(&args, b"disable\n");
    assert_eq!(threads(), 1);
    let mut x = Vec::new();
    if let Some(k) = refusal {
        assert_eq!(w, 0);
        x.push(k as f64);
    } else {
        for i in 0..if op == QR { n } else { m } {
            for j in 0..if op == TRANSPOSE { m } else { w } {
                x.push(if op == MUL { out[(j, i)] } else { out[(i, j)] });
            }
        }
    }
    let answer: Vec<u8> = x.iter().flat_map(|x| x.to_le_bytes()).collect();
    let path = dir.join(format!("{row}.faer"));
    if rounds == 0 {
        let h = unpack(&fs::read(dir.join(format!("{row}.hirsel"))).unwrap());
        let he = oracle::check(row, op, m, n, w, a, b, &h);
        let fe = oracle::check(row, op, m, n, w, a, b, &x);
        eprintln!("{row} hirsel={he:e} faer={fe:e} pulp=v3 threads=1");
        fs::write(path, &answer).unwrap();
    } else {
        assert!(
            fs::read(path).unwrap() == answer,
            "{row}: faer output changed"
        );
    }
    let guard = x.iter().fold(0u64, |acc, &v| {
        acc.wrapping_mul(31)
            .wrapping_add((v * 4096.0 + 4294967296.375) as u64)
    });
    let bytes = answer.len();
    let units = count * reps;
    println!(
        r#"{{"units":{units},"bytes":{bytes},"guard":"{guard:016x}","kernel_ns":{kernel_ns}}}"#
    );
}
