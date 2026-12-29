use std::{fs, path::Path};

pub type Gate = [usize; 4];

pub struct Dag {
    pub vars: usize,
    pub width: usize,
    pub capacity: usize,
    pub gates: Vec<Gate>,
}

impl Dag {
    pub fn read(data: &[u8]) -> Vec<Dag> {
        let mut words = data
            .chunks_exact(4)
            .map(|w| u32::from_le_bytes(w.try_into().unwrap()) as usize);
        let mut all = vec![];
        while let Some(vars) = words.next() {
            let width = words.next().unwrap();
            let capacity = words.next().unwrap();
            let count = words.next().unwrap();
            let gates = (0..count)
                .map(|_| std::array::from_fn(|_| words.next().unwrap()))
                .collect();
            all.push(Dag {
                vars,
                width,
                capacity,
                gates,
            });
        }
        assert_eq!(all.len(), 325);
        all
    }

    fn gate(&mut self, op: usize, a: usize, b: usize, c: usize) -> usize {
        self.gates.push([op, a, b, c]);
        self.vars + 1 + self.gates.len()
    }
    fn and(&mut self, a: usize, b: usize) -> usize {
        self.gate(1, a, b, 0)
    }
    fn or(&mut self, a: usize, b: usize) -> usize {
        self.gate(2, a, b, 0)
    }
    fn xor(&mut self, a: usize, b: usize) -> usize {
        self.gate(3, a, b, 0)
    }
    fn not(&mut self, a: usize) -> usize {
        self.gate(4, a, 0, 0)
    }
    fn ite(&mut self, a: usize, b: usize, c: usize) -> usize {
        self.gate(5, a, b, c)
    }
}

struct SplitMix64(u64);
impl SplitMix64 {
    fn next(&mut self) -> usize {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        (z ^ (z >> 31)) as usize
    }
    fn shuffle(&mut self, xs: &mut [usize]) {
        for i in (1..xs.len()).rev() {
            xs.swap(i, self.next() % (i + 1));
        }
    }
}

fn queens(n: usize) -> Dag {
    let bits = usize::BITS as usize - (n - 1).leading_zeros() as usize;
    let mut d = Dag {
        vars: n * bits,
        width: 0,
        capacity: 1 << 20,
        gates: vec![],
    };
    let mut cells = vec![vec![0; n]; n];
    let mut root = 1;
    for row in 0..n {
        let mut legal = 0;
        for col in 0..n {
            let mut here = 1;
            for k in (0..bits).rev() {
                let var = 2 + row * bits + k;
                here = if col >> k & 1 == 1 {
                    d.ite(var, here, 0)
                } else {
                    d.ite(var, 0, here)
                };
            }
            cells[row][col] = here;
            let mut attack = 0;
            for prev in (0..row).rev() {
                for j in 0..n {
                    if j == col || j.abs_diff(col) == row - prev {
                        attack = d.or(cells[prev][j], attack);
                    }
                }
            }
            let safe = d.not(attack);
            legal = d.ite(here, safe, legal);
        }
        root = d.and(root, legal);
    }
    d
}

fn proof(i: usize, rng: &mut SplitMix64) -> Dag {
    let width = if i % 2 == 0 { 16 } else { 24 };
    let kind = i / 2 % 8;
    let mut d = Dag {
        vars: 0,
        width,
        capacity: 1 << 16,
        gates: vec![[0; 4]; width],
    };
    let mut next = 2;
    let mut slots: Vec<_> = (0..width).collect();
    for (column, n) in match kind {
        2 | 3 => [6, 5, 0],
        4 => [4, 5, 4],
        5 => [width, 0, 0],
        _ => [width, width, 0],
    }
    .into_iter()
    .enumerate()
    {
        rng.shuffle(&mut slots);
        for &bit in &slots[..n] {
            d.gates[bit][column + 1] = next;
            next += 1;
        }
    }
    d.vars = next - 2;
    // Keep corresponding adder bits adjacent, randomizing the order within a level pair.
    if d.vars == 2 * width {
        for (k, g) in d.gates.iter_mut().enumerate() {
            let swap = rng.next() & 1;
            g[1] = 2 + 2 * k + swap;
            g[2] = 2 + 2 * k + 1 - swap;
        }
    }
    if kind == 5 {
        for (k, g) in d.gates.iter_mut().enumerate() {
            g[1] = (k ^ ((i / 32 >> (k / 2)) & 1)) + 2;
        }
    }
    let div = 3 + 2 * (rng.next() % 4);
    let mut gates = match kind {
        0 => vec![[10, 0, 1, width], [10, 1, 0, width], [15, 3, 4, 0]],
        1 => vec![[10, 0, 1, width], [11, 3, 1, width], [15, 4, 0, 0]],
        2 => vec![[12, 0, 1, 0], [12, 1, 0, 0], [15, 3, 4, 0]],
        3 => vec![
            [21, 0, 0, 64 - width],
            [13, 3, 1, 0],
            [13, 1, 3, 0],
            [15, 4, 6, 0],
            [15, 5, 7, 0],
            [1, 8, 9, 0],
        ],
        4 => vec![
            [10, 1, 2, 64],
            [12, 0, 3, 0],
            [12, 0, 1, 0],
            [12, 0, 2, 0],
            [10, 5, 6, 64],
            [15, 4, 7, 0],
        ],
        5 => vec![
            [14, 0, 0, div],
            [20, 0, 0, div],
            [12, 3, 5, 0],
            [10, 6, 4, 64],
            [15, 7, 0, 0],
            [16, 4, 5, 0],
            [1, 8, 9, 0],
        ],
        6 => vec![[16, 0, 1, 0], [16, 1, 0, 0], [1, 3, 4, 0]],
        _ => vec![
            [16, 0, 1, 0],
            [16, 1, 0, 0],
            [15, 0, 1, 0],
            [2, 3, 4, 0],
            [2, 6, 5, 0],
        ],
    };
    if (i / 16) % 2 == 1 {
        gates.push([
            4,
            2 + gates.len() + gates.iter().filter(|g| matches!(g[0], 13 | 14)).count(),
            0,
            0,
        ]);
    }
    d.gates.extend(gates);
    d
}

fn counter(i: usize, rng: &mut SplitMix64) -> Dag {
    let mut d = Dag {
        vars: 64,
        width: 0,
        capacity: 1 << 15,
        gates: vec![],
    };
    let mut acc = 0;
    for k in (0..15).rev() {
        let x = 2 + 4 * k;
        let y = d.xor(x + 1, x + 2);
        let z = if rng.next() & 1 == 0 {
            d.and(y, x + 3)
        } else {
            d.or(y, x + 3)
        };
        let other = d.not(y);
        let local = if rng.next() & 1 == 0 {
            d.ite(x, z, other)
        } else {
            d.ite(x, other, z)
        };
        acc = d.xor(acc, local);
    }
    let q = d.xor(62, 63);
    let r = d.ite(64, q, 62);
    let t = d.xor(acc, r);
    let res = if i % 2 == 0 { t } else { d.not(t) };
    d.xor(65, res);
    d
}

fn saturation(bits: usize) -> Dag {
    let mut d = Dag {
        vars: 2 * bits,
        width: 0,
        capacity: 1 << 20,
        gates: vec![],
    };
    let mut root = 1;
    for i in (0..bits).rev() {
        let diff = d.xor(2 + i, 2 + i + bits);
        let same = d.not(diff);
        root = d.and(root, same);
    }
    d
}

pub fn generate(dir: &Path) {
    let mut rng = SplitMix64(0x42444431);
    let mut all: Vec<_> = (8..=10).map(queens).collect();
    all.extend((0..256).map(|i| proof(i, &mut rng)));
    all.extend((0..64).map(|i| counter(i, &mut rng)));
    all.extend([saturation(20), saturation(21)]);
    let unique: std::collections::HashSet<_> = all.iter().map(|d| &d.gates).collect();
    assert_eq!(unique.len(), 325);
    let mut data = vec![];
    for d in all {
        for x in [d.vars, d.width, d.capacity, d.gates.len()]
            .into_iter()
            .chain(d.gates.into_iter().flatten())
        {
            data.extend(u32::try_from(x).unwrap().to_le_bytes());
        }
    }
    fs::write(dir.join("dag.bin"), data).unwrap();
}
