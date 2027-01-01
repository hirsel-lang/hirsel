use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::time::Instant;

const NONE: u32 = u32::MAX;
const INF: u64 = u64::MAX;

#[derive(Clone, Copy, Default)]
struct Link {
    to: u32,
    cost: u32,
}

struct Rows {
    offsets: Vec<usize>,
    links: Vec<Link>,
}

impl Rows {
    fn build(n: usize, edges: &[(u32, u32, u32)], reverse: bool) -> Self {
        let endpoints = |&(u, v, w): &(u32, u32, u32)| {
            if reverse {
                (v as usize, Link { to: u, cost: w })
            } else {
                (u as usize, Link { to: v, cost: w })
            }
        };
        let mut offsets = vec![0; n + 1];
        for (u, _) in edges.iter().map(endpoints) {
            offsets[u + 1] += 1;
        }
        let mut total = 0;
        for x in &mut offsets[1..] {
            let count = *x;
            *x = total;
            total += count;
        }
        let mut links = vec![Link::default(); total];
        for (u, link) in edges.iter().map(endpoints) {
            links[offsets[u + 1]] = link;
            offsets[u + 1] += 1;
        }
        Self { offsets, links }
    }

    fn row(&self, u: usize) -> &[Link] {
        &self.links[self.offsets[u]..self.offsets[u + 1]]
    }

    fn set(&mut self, u: usize, v: usize, cost: u32, work: &mut Work) {
        for edge in &mut self.links[self.offsets[u]..self.offsets[u + 1]] {
            work.scanned += 1;
            if edge.to as usize == v {
                edge.cost = cost;
                return;
            }
        }
        panic!("edit outside initial edge set");
    }
}

#[derive(Default)]
struct Work {
    scanned: u64,
    settled: u64,
    rebuilt: u64,
}

struct Field {
    out: Rows,
    incoming: Rows,
    distance: Vec<u64>,
    next: Vec<u32>,
    heap: BinaryHeap<Reverse<(u64, u32)>>,
    affected: Vec<u32>,
    work: Work,
}

impl Field {
    fn new(n: usize) -> Self {
        let mut edges = Vec::with_capacity(n * 3);
        for (length, weight) in [(1, 1), (2, 3), (3, 2)] {
            for u in 0..n - length {
                edges.push((u as u32, (u + length) as u32, weight));
            }
        }
        let mut f = Self {
            out: Rows::build(n, &edges, false),
            incoming: Rows::build(n, &edges, true),
            distance: vec![INF; n],
            next: vec![NONE; n],
            heap: BinaryHeap::new(),
            affected: Vec::new(),
            work: Work::default(),
        };
        f.distance[n - 1] = 0;
        f.heap.push(Reverse((0, (n - 1) as u32)));
        f.settle();
        f.work = Work::default();
        f
    }

    fn settle(&mut self) {
        while let Some(Reverse((d, u))) = self.heap.pop() {
            if self.distance[u as usize] != d {
                continue;
            }
            self.work.settled += 1;
            let links = self.incoming.row(u as usize);
            self.work.scanned += links.len() as u64;
            for &link in links {
                if link.cost == 0 {
                    continue;
                }
                let v = link.to as usize;
                let candidate = d + u64::from(link.cost);
                if candidate < self.distance[v] {
                    self.distance[v] = candidate;
                    self.next[v] = u;
                    self.heap.push(Reverse((candidate, link.to)));
                } else if candidate == self.distance[v] {
                    self.next[v] = self.next[v].min(u);
                }
            }
        }
    }

    fn best(&mut self, u: usize) -> (u64, u32) {
        let row = self.out.row(u);
        self.work.scanned += row.len() as u64;
        row.iter()
            .filter_map(|&link| {
                let d = self.distance[link.to as usize];
                if d == INF || link.cost == 0 {
                    None
                } else {
                    Some((d + u64::from(link.cost), link.to))
                }
            })
            .min()
            .unwrap_or((INF, NONE))
    }

    fn repair(&mut self, u: usize, v: usize, cost: u32) {
        self.out.set(u, v, cost, &mut self.work);
        self.incoming.set(v, u, cost, &mut self.work);
        let (d, hop) = self.best(u);
        if d <= self.distance[u] {
            self.next[u] = hop;
            if d < self.distance[u] {
                self.distance[u] = d;
                self.heap.push(Reverse((d, u as u32)));
                self.settle();
            }
            return;
        }

        self.affected.clear();
        self.affected.push(u as u32);
        let mut cursor = 0;
        while cursor < self.affected.len() {
            let node = self.affected[cursor];
            cursor += 1;
            self.distance[node as usize] = INF;
            self.next[node as usize] = NONE;
            let links = self.incoming.row(node as usize);
            self.work.scanned += links.len() as u64;
            for link in links {
                if self.next[link.to as usize] == node {
                    self.affected.push(link.to);
                }
            }
        }
        self.work.rebuilt += self.affected.len() as u64;
        for index in 0..self.affected.len() {
            let node = self.affected[index];
            let (best, to) = self.best(node as usize);
            if best != INF {
                self.distance[node as usize] = best;
                self.next[node as usize] = to;
                self.heap.push(Reverse((best, node)));
            }
        }
        self.settle();
    }

    fn digest(&self, mut h: u64) -> u64 {
        for (&d, &v) in self.distance.iter().zip(&self.next) {
            h = mix(mix(h, d.wrapping_add(1)), u64::from(v.wrapping_add(1)));
        }
        h
    }
}

fn mix(h: u64, x: u64) -> u64 {
    let a = h.wrapping_add(x).wrapping_add(0x9e3779b97f4a7c15);
    let mut z = (a ^ (x + 1).wrapping_mul(0xd1b54a32d192ed03)).wrapping_add(0x9e3779b97f4a7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    a.wrapping_add(z ^ (z >> 31))
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    assert!(args.len() == 5 || args.len() == 6 && args[5] == "--perturb");
    assert_eq!(args[1], "incremental");
    let nodes: usize = args[2].parse().unwrap();
    let edits: usize = args[3].parse().unwrap();
    let queries: usize = args[4].parse().unwrap();
    assert!((4..=262_144).contains(&nodes) && edits <= 4096 && queries <= 254);
    let begin = Instant::now();
    let mut field = Field::new(nodes);
    let mut steps = Vec::with_capacity(edits);
    let mut updates_ns = 0u128;
    let mut oracle = mix(mix(0, nodes as u64), (nodes - 1) as u64);
    for serial in 0..edits {
        let u = (serial * 37 + 3) % (nodes - 1);
        let cost = if serial % 11 == 10 {
            0
        } else {
            1 + serial as u32 % 7
        };
        let before = field.work.settled;
        let start = Instant::now();
        field.repair(u, u + 1, cost);
        updates_ns += start.elapsed().as_nanos();
        steps.push(field.work.settled - before);
        oracle = field.digest(oracle);
    }
    for q in 0..queries {
        let v = (q * 97 + nodes / 3) % nodes;
        oracle = mix(oracle, v as u64);
        oracle = mix(oracle, field.distance[v].wrapping_add(1));
        oracle = mix(oracle, u64::from(field.next[v].wrapping_add(1)));
    }
    let elapsed = begin.elapsed().as_nanos();
    if args.len() == 6 {
        oracle = oracle.wrapping_add(1);
    }
    let Work {
        scanned,
        settled,
        rebuilt,
    } = field.work;
    let rejected = u8::from(oracle != oracle.wrapping_add(1));
    println!(
        r#"{{"mode":"incremental","nodes":{nodes},"edits":{edits},"queries":{queries},"settled":{settled},"scanned":{scanned},"rebuilt":{rebuilt},"steps":{steps:?},"oracle":{oracle},"rejected":{rejected},"updates_ns":{updates_ns},"kernel_ns":{elapsed}}}"#
    );
}
