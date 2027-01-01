use std::fs::{self, File};
use std::hint::black_box;
use std::io::{BufWriter, Read, Write};
use std::ops::Range;
use std::time::Instant;

#[derive(Default)]
struct Matrix {
    row: Vec<u32>,
    col: Vec<u32>,
    val: Vec<u32>,
}

impl Matrix {
    fn read(path: &str, weighted: bool) -> (Self, usize) {
        let data = fs::read(path).unwrap();
        assert_eq!(data.len() % 4, 0);
        let mut words = data
            .chunks_exact(4)
            .map(|w| u32::from_le_bytes(w.try_into().unwrap()));
        let n = words.next().unwrap() as usize;
        let root = words.next().unwrap() as usize;
        assert!(n <= 2_097_152 && root < n && words.len() > n);
        let row: Vec<_> = words.by_ref().take(n + 1).collect();
        assert_eq!(row[0], 0);
        assert!(row.is_sorted() && words.len() == row[n] as usize && words.len() <= 20_000_000);
        let col: Vec<_> = words.collect();
        let val = if weighted {
            (0..row[n]).map(|k| 1 + k % 7).collect()
        } else {
            Vec::new()
        };
        let a = Self { row, col, val };
        for u in 0..n {
            let links = &a.col[a.span(u)];
            assert!(links.last().is_none_or(|&v| (v as usize) < n));
            assert!(links.windows(2).all(|p| p[0] < p[1]));
        }
        (a, root)
    }

    fn n(&self) -> usize {
        self.row.len() - 1
    }

    fn span(&self, u: usize) -> Range<usize> {
        self.row[u] as usize..self.row[u + 1] as usize
    }

    fn spmv(&self, x: &[u32], y: &mut [u32]) {
        for (u, result) in y.iter_mut().enumerate() {
            let r = self.span(u);
            *result = self.col[r.clone()]
                .iter()
                .zip(&self.val[r])
                .map(|(&v, &w)| w * x[v as usize])
                .sum();
        }
    }

    fn pagerank(&self, degree: &[f64], rank: &mut [f64], outgoing: &mut [f64]) {
        let initial = 1.0 / rank.len() as f64;
        let base = (1.0 - 0.85) * initial;
        rank.fill(initial);
        for _ in 0..4 {
            for ((x, &p), &d) in outgoing.iter_mut().zip(rank.iter()).zip(degree) {
                *x = p / d;
            }
            for (u, p) in rank.iter_mut().enumerate() {
                let mut total = 0.0;
                for &v in &self.col[self.span(u)] {
                    total += outgoing[v as usize];
                }
                *p = base + 0.85 * total;
            }
        }
    }

    fn triangles(&self) -> u64 {
        let mut count = 0;
        for u in 0..self.n() {
            let row = &self.col[self.span(u)];
            for (k, &v) in row.iter().enumerate() {
                if v as usize >= u {
                    break;
                }
                let other = &self.col[self.span(v as usize)];
                let (mut i, mut j) = (0, 0);
                while i < k && j < other.len() {
                    let x = row[i];
                    let y = other[j];
                    count += u64::from(x == y);
                    i += usize::from(x <= y);
                    j += usize::from(x >= y);
                }
            }
        }
        count
    }

    fn scatter(&self, dst: &[u32], row: &mut [u32], cursor: &mut [u32], col: &mut [u32]) {
        cursor.fill(0);
        for &u in &self.col {
            cursor[u as usize] += 1;
        }
        let mut total = 0;
        for (count, end) in cursor.iter_mut().zip(&mut row[1..]) {
            *end = total + *count;
            *count = total;
            total = *end;
        }
        for (&u, &v) in self.col.iter().zip(dst) {
            let at = &mut cursor[u as usize];
            col[*at as usize] = v;
            *at += 1;
        }
    }

    fn product<const HASH: bool>(&self, b: &Matrix) -> Matrix {
        let n = self.n();
        let masks: Vec<_> = if HASH {
            (0..n)
                .map(|u| {
                    let terms: usize = self.col[self.span(u)]
                        .iter()
                        .map(|&v| b.span(v as usize).len())
                        .sum();
                    (terms.min(n) + 1).next_power_of_two() - 1
                })
                .collect()
        } else {
            Vec::new()
        };
        let mut keys = vec![0u64; masks.iter().copied().max().map_or(0, |m| m + 1)];
        let mut marks = vec![0u32; if HASH { 0 } else { n }];
        let mut out = Matrix {
            row: vec![0; n + 1],
            ..Default::default()
        };
        for numeric in [false, true] {
            let mut end = 0u32;
            for u in 0..n {
                let start = end;
                let mask = if HASH { masks[u] } else { 0 };
                for p in self.span(u) {
                    for q in b.span(self.col[p] as usize) {
                        let j = b.col[q];
                        let slot = if HASH {
                            let mut h = j.wrapping_mul(2_654_435_761) as usize & mask;
                            loop {
                                let key = keys[h];
                                let pos = (key >> 32) as u32;
                                if pos <= start {
                                    keys[h] = (u64::from(end + 1) << 32) | u64::from(j);
                                    break 0;
                                }
                                if key as u32 == j {
                                    break pos;
                                }
                                h = (h + 1) & mask;
                            }
                        } else {
                            let entry = &mut marks[j as usize];
                            if *entry <= start {
                                *entry = end + 1;
                                0
                            } else {
                                *entry
                            }
                        };
                        if slot == 0 {
                            if numeric {
                                out.col[end as usize] = j;
                                out.val[end as usize] = self.val[p] * b.val[q];
                            }
                            end += 1;
                        } else if numeric {
                            out.val[(slot - 1) as usize] += self.val[p] * b.val[q];
                        }
                    }
                }
                if !numeric {
                    out.row[u + 1] = end;
                }
            }
            if !numeric {
                marks.fill(0);
                keys.fill(0);
                out.col.resize(end as usize, 0);
                out.val.resize(end as usize, 0);
            }
        }
        out
    }
}

struct Search {
    depth: Vec<u32>,
    queue: Vec<u32>,
    seen: Vec<u64>,
    front: Vec<u64>,
    next: Vec<u64>,
}

impl Search {
    fn new(n: usize) -> Self {
        let words = n.div_ceil(64);
        Self {
            depth: vec![0; n],
            queue: Vec::with_capacity(n),
            seen: vec![0; words],
            front: vec![0; words],
            next: vec![0; words],
        }
    }

    fn run(&mut self, a: &Matrix, root: usize) {
        let n = a.n();
        self.depth.fill(u32::MAX);
        self.depth[root] = 0;
        self.seen.fill(0);
        self.queue.clear();
        self.queue.push(root as u32);
        let mut level = 0;
        let mut start = 0;
        let mut remaining = a.col.len();
        let mut scout = a.span(root).len();
        while start < self.queue.len() {
            let stop = self.queue.len();
            if scout <= remaining / 15 {
                remaining -= scout;
                level += 1;
                scout = 0;
                for i in start..stop {
                    for &v in &a.col[a.span(self.queue[i] as usize)] {
                        let d = &mut self.depth[v as usize];
                        if *d == u32::MAX {
                            *d = level;
                            self.queue.push(v);
                            scout += a.span(v as usize).len();
                        }
                    }
                }
                start = stop;
                continue;
            }

            self.front.fill(0);
            for &u in &self.queue[..start] {
                self.seen[(u >> 6) as usize] |= 1u64 << (u & 63);
            }
            for &u in &self.queue[start..] {
                self.front[(u >> 6) as usize] |= 1u64 << (u & 63);
            }
            let mut awake = stop - start;
            loop {
                let prior = awake;
                awake = 0;
                level += 1;
                for (word, dest) in self.next.iter_mut().enumerate() {
                    let visited = self.seen[word] | self.front[word];
                    let mut todo = !visited;
                    let mut found = 0u64;
                    while todo != 0 {
                        let u = (word << 6) + todo.trailing_zeros() as usize;
                        if u >= n {
                            break;
                        }
                        if a.col[a.span(u)]
                            .iter()
                            .any(|&v| self.front[(v >> 6) as usize] & (1u64 << (v & 63)) != 0)
                        {
                            self.depth[u] = level;
                            found |= 1u64 << (u & 63);
                        }
                        todo &= todo - 1;
                    }
                    *dest = found;
                    self.seen[word] = visited | found;
                    awake += found.count_ones() as usize;
                }
                std::mem::swap(&mut self.front, &mut self.next);
                if awake < prior && awake <= n / 18 {
                    break;
                }
            }
            self.queue.clear();
            for (word, &bits) in self.front.iter().enumerate() {
                let mut pending = bits;
                while pending != 0 {
                    self.queue
                        .push((word as u32) * 64 + pending.trailing_zeros());
                    pending &= pending - 1;
                }
            }
            start = 0;
            scout = 1;
        }
    }
}

struct Output {
    digest: u64,
    dump: Option<BufWriter<File>>,
}

impl Output {
    fn word(&mut self, value: u32) {
        self.digest = (self.digest ^ u64::from(value)).wrapping_mul(1_099_511_628_211);
        if let Some(writer) = &mut self.dump {
            writer.write_all(&value.to_le_bytes()).unwrap();
        }
    }

    fn wide(&mut self, value: u64) {
        self.word(value as u32);
        self.word((value >> 32) as u32);
    }

    fn words(&mut self, values: &[u32]) {
        for &v in values {
            self.word(v);
        }
    }

    fn product(&mut self, a: &Matrix) {
        self.words(&a.row);
        let mut entries = Vec::new();
        for u in 0..a.n() {
            let r = a.span(u);
            let row = a.col[r.clone()]
                .iter()
                .zip(&a.val[r])
                .map(|(&j, &v)| (j, v));
            if self.dump.is_some() {
                entries.clear();
                entries.extend(row);
                entries.sort_unstable();
                assert!(entries.windows(2).all(|v| v[0].0 != v[1].0));
                for &(j, v) in &entries {
                    assert_ne!(v, 0);
                    self.word(j);
                    self.word(v);
                }
            } else {
                for (j, v) in row {
                    self.word(j);
                    self.word(v);
                }
            }
        }
    }
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    assert!(matches!(args.len(), 4 | 5 | 7));
    let op = args[1].as_str();
    let path = &args[2];
    let rounds: usize = args[3].parse().unwrap();
    assert!((1..=1_000_000).contains(&rounds));
    let toggle = |command: &[u8]| {
        if args.len() != 7 {
            return;
        }
        assert_eq!(args[4], "--perf-fifo");
        if !std::path::Path::new(&args[5]).exists() && !std::path::Path::new(&args[6]).exists() {
            return;
        }
        File::options()
            .write(true)
            .open(&args[5])
            .unwrap()
            .write_all(command)
            .unwrap();
        let mut reply = [0; 5];
        File::open(&args[6])
            .unwrap()
            .read_exact(&mut reply)
            .unwrap();
        assert_eq!(&reply, b"ack\n\0");
    };
    let measure = |run: &mut dyn FnMut()| {
        toggle(b"enable\n");
        let start = Instant::now();
        for _ in 0..rounds {
            run();
        }
        let elapsed = start.elapsed().as_nanos();
        toggle(b"disable\n");
        elapsed
    };
    let mut out = Output {
        digest: 14_695_981_039_346_656_037,
        dump: (args.len() == 5).then(|| BufWriter::new(File::create(&args[4]).unwrap())),
    };
    let (a, root) = Matrix::read(path, matches!(op, "spmv" | "dense" | "hash"));
    let n = a.n();
    let mut units = a.col.len();
    let ns = match op {
        "spmv" => {
            let x: Vec<_> = (0..n).map(|i| (1 + i % 251) as u32).collect();
            let mut y = vec![0; n];
            let t = measure(&mut || {
                a.spmv(&x, &mut y);
                black_box(&y);
            });
            out.words(&y);
            t
        }
        "pagerank" => {
            let degrees: Vec<_> = (0..n).map(|u| a.span(u).len().max(1) as f64).collect();
            let mut rank = vec![0.0; n];
            let mut outgoing = vec![0.0; n];
            let t = measure(&mut || {
                a.pagerank(&degrees, &mut rank, &mut outgoing);
                black_box(&rank);
            });
            units *= 4;
            for value in rank {
                out.wide(value.to_bits());
            }
            t
        }
        "bfs" => {
            let mut search = Search::new(n);
            let t = measure(&mut || {
                search.run(&a, root);
                black_box(&search.depth);
            });
            out.words(&search.depth);
            t
        }
        "triangles" => {
            let mut total = 0u64;
            let t = measure(&mut || {
                total += black_box(&a).triangles();
            });
            out.wide(total);
            t
        }
        "build" => {
            let mut row = vec![0; n + 1];
            let mut cursor = vec![0; n];
            let mut col = vec![0; units];
            let dst: Vec<_> = (0..n)
                .flat_map(|u| std::iter::repeat_n(u as u32, a.span(u).len()))
                .collect();
            let t = measure(&mut || {
                a.scatter(&dst, &mut row, &mut cursor, &mut col);
                black_box((&row, &col));
            });
            assert!(row == a.row && col == a.col);
            out.words(&row);
            out.words(&col);
            t
        }
        "dense" | "hash" => {
            let (b, _) = Matrix::read(&format!("{path}.b"), true);
            assert_eq!(a.n(), b.n());
            units = a.col.iter().map(|&k| b.span(k as usize).len()).sum();
            let mut c = Matrix::default();
            let t = measure(&mut || {
                c = if op == "hash" {
                    a.product::<true>(&b)
                } else {
                    a.product::<false>(&b)
                };
                black_box(&c);
            });
            out.product(&c);
            t
        }
        _ => panic!("unknown sparse operation"),
    };
    if let Some(file) = &mut out.dump {
        file.flush().unwrap();
    }
    let digest = out.digest;
    let units = rounds.checked_mul(units).unwrap();
    println!(r#"{{"rounds":{rounds},"units":{units},"digest":"{digest:016x}","kernel_ns":{ns}}}"#);
}
