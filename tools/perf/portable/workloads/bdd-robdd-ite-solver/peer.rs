mod corpus;
use corpus::Dag;
use oxidd::{
    BooleanFunction, Function, Manager, ManagerRef,
    bdd::{BDDFunction as F, BDDManagerRef, new_manager},
    util::{AllocResult, OptBool},
};
use std::{
    env,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::Path,
    process::{Command, Stdio},
    time::Instant,
};

type Word = Vec<F>;

fn add(a: &Word, b: &Word, mut carry: F, width: usize, zero: &F) -> (Word, F) {
    let mut out = Vec::with_capacity(64);
    for i in 0..width {
        let half = a[i].xor(&b[i]).unwrap();
        out.push(half.xor(&carry).unwrap());
        carry = half.ite(&carry, &a[i]).unwrap();
    }
    out.resize(64, zero.clone());
    (out, carry)
}

fn sub(a: &Word, b: &Word, width: usize, vars: &[F]) -> (Word, F) {
    let flipped = b.iter().map(|bit| bit.not().unwrap()).collect();
    add(a, &flipped, vars[1].clone(), width, &vars[0])
}

fn product(a: &Word, b: &Word, wide: bool, zero: &F) -> (Word, Word) {
    let mut lo = vec![zero.clone(); 64];
    let mut hi = lo.clone();
    for (i, x) in b.iter().enumerate() {
        if x == zero {
            continue;
        }
        let row = (0..64)
            .map(|k| x.ite(if k < i { zero } else { &a[k - i] }, zero).unwrap())
            .collect();
        let carry;
        (lo, carry) = add(&lo, &row, zero.clone(), 64, zero);
        if wide {
            let row = (0..64)
                .map(|k| {
                    x.ite(if k < i { &a[64 - i + k] } else { zero }, zero)
                        .unwrap()
                })
                .collect();
            hi = add(&hi, &row, carry, 64, zero).0;
        }
    }
    (lo, hi)
}

fn divide(a: &Word, b: &Word, vars: &[F]) -> (Word, Word) {
    let mut q = vec![vars[0].clone(); 64];
    let mut r = q.clone();
    for i in (0..64).rev() {
        let over = r.pop().unwrap();
        r.insert(0, a[i].clone());
        let (diff, carry) = sub(&r, b, 64, vars);
        let fits = over.or(&carry).unwrap();
        for (x, y) in r.iter_mut().zip(diff) {
            *x = fits.ite(&y, x).unwrap();
        }
        q[i] = fits;
    }
    (q, r)
}

fn proof(d: &Dag, vars: &[F]) -> Vec<Word> {
    let constant = |n: usize| (0..64).map(|k| vars[n >> k & 1].clone()).collect::<Word>();
    let mut v = vec![constant(0); 3];
    for (i, g) in d.gates[..d.width].iter().enumerate() {
        for j in 0..3 {
            v[j][i] = vars[g[j + 1]].clone();
        }
    }
    for &[op, i, j, n] in &d.gates[d.width..] {
        let (a, b) = (&v[i], &v[j]);
        let word = match op {
            1 => vec![a[0].and(&b[0]).unwrap()],
            2 => vec![a[0].or(&b[0]).unwrap()],
            4 => vec![a[0].not().unwrap()],
            10 => add(a, b, vars[0].clone(), n, &vars[0]).0,
            11 => sub(a, b, n, vars).0,
            12 => product(a, b, false, &vars[0]).0,
            13 | 14 => {
                let (l, h) = if op == 13 {
                    product(a, b, true, &vars[0])
                } else {
                    divide(a, &constant(n), vars)
                };
                v.push(l);
                h
            }
            15 => {
                let mut same = vars[1].clone();
                for k in (0..64).rev() {
                    same = a[k].xor(&b[k]).unwrap().not().unwrap().and(&same).unwrap();
                }
                vec![same]
            }
            16 => vec![sub(a, b, 64, vars).1.not().unwrap()],
            20 => constant(n),
            21 => (0..64)
                .map(|k| {
                    if k < n {
                        vars[0].clone()
                    } else {
                        a[k - n].clone()
                    }
                })
                .collect(),
            _ => panic!("word gate {op}"),
        };
        v.push(word);
    }
    v
}

fn solve(d: &Dag, m: &BDDManagerRef) -> AllocResult<Vec<Word>> {
    let mut v = m.with_manager_exclusive(|mgr| -> AllocResult<Word> {
        mgr.add_vars(d.vars as u32);
        let mut v = vec![F::f(mgr), F::t(mgr)];
        for i in 0..d.vars {
            v.push(F::var(mgr, i as u32)?);
        }
        Ok(v)
    })?;
    if d.width != 0 {
        return Ok(proof(d, &v));
    }
    for &[op, a, b, c] in &d.gates {
        v.push(match op {
            1 => v[a].and(&v[b])?,
            2 => v[a].or(&v[b])?,
            3 => v[a].xor(&v[b])?,
            4 => v[a].not()?,
            5 => v[a].ite(&v[b], &v[c])?,
            _ => panic!("bit gate {op}"),
        });
    }
    Ok(vec![vec![v.pop().unwrap()]])
}

fn direct(d: &Dag, mask: u64) -> bool {
    let mut v = vec![false, true];
    v.extend((0..d.vars).map(|k| mask >> k & 1 != 0));
    for &[op, a, b, c] in &d.gates {
        v.push(match op {
            1 => v[a] && v[b],
            2 => v[a] || v[b],
            3 => v[a] ^ v[b],
            4 => !v[a],
            5 => {
                if v[a] {
                    v[b]
                } else {
                    v[c]
                }
            }
            _ => unreachable!(),
        });
    }
    *v.last().unwrap()
}

fn witness(d: &Dag, f: &F, cube: &[OptBool]) -> u64 {
    let mask = cube
        .iter()
        .enumerate()
        .fold(0, |m, (k, b)| m | (((*b == OptBool::True) as u64) << k));
    assert!(f.eval((0..d.vars as u32).map(|k| (k, mask >> k & 1 != 0))) && direct(d, mask));
    mask
}

fn record(idx: usize, d: &Dag, answer: &AllocResult<Vec<Word>>, out: &mut Vec<u8>) {
    out.extend((idx as u32).to_le_bytes());
    if idx >= 323 {
        assert!(answer.is_err());
        out.push(3);
        return;
    }
    let v = answer.as_ref().unwrap();
    let f = &v.last().unwrap()[0];
    let verdict = if f.valid() {
        1
    } else if !f.satisfiable() {
        0
    } else {
        2
    };
    let mask = if d.width == 0 {
        assert_eq!(verdict, 2);
        witness(d, f, &f.pick_cube(|_, _, _| true).unwrap())
    } else {
        assert!(verdict <= 1);
        0
    };
    out.push(verdict);
    out.extend(mask.to_le_bytes());
    for x in v.iter().flatten() {
        out.extend((x.node_count() as u32).to_le_bytes());
    }
}

fn control(dir: Option<&Path>, cmd: &[u8]) {
    if let Some(dir) = dir {
        OpenOptions::new()
            .write(true)
            .open(dir.join("perf.ctl"))
            .unwrap()
            .write_all(cmd)
            .unwrap();
        let mut ack = [0; 5];
        File::open(dir.join("perf.ack"))
            .unwrap()
            .read_exact(&mut ack)
            .unwrap();
        assert_eq!(&ack, b"ack\n\0");
    }
}

fn sha(data: &[u8]) -> String {
    let mut child = Command::new("sha256sum")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(data).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout).unwrap()[..64].to_string()
}

fn main() {
    let args: Vec<_> = env::args().collect();
    let dir = Path::new(&args[1]);
    let op = args[2].as_str();
    if op == "generate" {
        return corpus::generate(dir);
    }
    let fifo = args
        .get(3)
        .map(Path::new)
        .filter(|p| p.join("perf.ctl").exists());
    let dags = Dag::read(&fs::read(dir.join("dag.bin")).unwrap());
    let ids: Vec<usize> = match op {
        "verify" => (0..325).collect(),
        "ite" => (0..3).chain(259..323).collect(),
        "prove" => (3..259).collect(),
        "example" => (259..323).collect(),
        _ => panic!("invalid op"),
    };
    let mut ns = 0;
    let mut out = vec![];
    for batch in ids.chunks(8) {
        let managers: Vec<_> = batch
            .iter()
            .map(|&i| {
                let cap = dags[i].capacity;
                new_manager(cap - 2, cap, 1)
            })
            .collect();
        let mut results = Vec::with_capacity(batch.len());
        let solve_all = |results: &mut Vec<_>| {
            for (&i, m) in batch.iter().zip(&managers) {
                results.push(solve(&dags[i], m));
            }
        };
        if op == "example" {
            solve_all(&mut results);
            let mut cubes = Vec::with_capacity(1024 * batch.len());
            control(fifo, b"enable\n");
            let start = Instant::now();
            for _ in 0..1024 {
                for v in &results {
                    cubes.push(v.as_ref().unwrap()[0][0].pick_cube(|_, _, _| true).unwrap());
                }
            }
            ns += start.elapsed().as_nanos();
            control(fifo, b"disable\n");
            for (k, cube) in cubes.iter().enumerate() {
                let j = k % batch.len();
                out.extend(
                    witness(&dags[batch[j]], &results[j].as_ref().unwrap()[0][0], cube)
                        .to_le_bytes(),
                );
            }
        } else {
            control(fifo, b"enable\n");
            let start = Instant::now();
            solve_all(&mut results);
            ns += start.elapsed().as_nanos();
            control(fifo, b"disable\n");
            for (&idx, result) in batch.iter().zip(&results) {
                record(idx, &dags[idx], result, &mut out);
            }
        }
    }
    let units = if op == "example" { 65536 } else { ids.len() };
    if op == "verify" {
        fs::write(dir.join("peer.bin"), &out).unwrap();
    }
    let digest = sha(&out);
    println!(r#"{{"op":"{op}","units":{units},"digest":"{digest}","kernel_ns":{ns}}}"#);
}
