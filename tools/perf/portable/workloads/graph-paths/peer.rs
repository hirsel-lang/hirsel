use std::env;
use std::fmt::Write;
use std::time::Instant;

#[cfg(fxhash)]
mod fast_map {
    use std::collections::HashMap as StdHashMap;
    use std::hash::{BuildHasher, Hasher};
    #[derive(Default, Clone, Copy)]
    pub struct FxHasher { hash: u64 }
    const K: u64 = 0x517cc1b727220a95;
    impl FxHasher {
        #[inline]
        fn add(&mut self, i: u64) { self.hash = (self.hash.rotate_left(5) ^ i).wrapping_mul(K); }
    }
    impl Hasher for FxHasher {
        #[inline]
        fn write(&mut self, mut b: &[u8]) {
            while b.len() >= 8 { self.add(u64::from_ne_bytes([b[0],b[1],b[2],b[3],b[4],b[5],b[6],b[7]])); b = &b[8..]; }
            if b.len() >= 4 { self.add(u32::from_ne_bytes([b[0],b[1],b[2],b[3]]) as u64); b = &b[4..]; }
            if b.len() >= 2 { self.add(u16::from_ne_bytes([b[0],b[1]]) as u64); b = &b[2..]; }
            if !b.is_empty() { self.add(b[0] as u64); }
        }
        #[inline] fn write_u8(&mut self, i: u8) { self.add(i as u64); }
        #[inline] fn write_u16(&mut self, i: u16) { self.add(i as u64); }
        #[inline] fn write_u32(&mut self, i: u32) { self.add(i as u64); }
        #[inline] fn write_u64(&mut self, i: u64) { self.add(i); }
        #[inline] fn write_usize(&mut self, i: usize) { self.add(i as u64); }
        #[inline] fn finish(&self) -> u64 { self.hash }
    }
    #[derive(Default, Clone, Copy)]
    pub struct FxBuildHasher;
    impl BuildHasher for FxBuildHasher {
        type Hasher = FxHasher;
        #[inline] fn build_hasher(&self) -> FxHasher { FxHasher::default() }
    }
    pub type Map<K, V> = StdHashMap<K, V, FxBuildHasher>;
    #[inline] pub fn new_map<K, V>() -> Map<K, V> { StdHashMap::with_hasher(FxBuildHasher) }
}

#[cfg(not(fxhash))]
mod fast_map {
    use std::collections::HashMap as StdHashMap;
    pub type Map<K, V> = StdHashMap<K, V>;
    #[inline] pub fn new_map<K, V>() -> Map<K, V> { StdHashMap::new() }
}

use fast_map::{new_map, Map};

#[allow(dead_code)]
struct NodeAttr {
    name: String,
    zone: String,
    kind: String,
    weight: u64,
    tags: Vec<String>,
}

#[allow(dead_code)]
struct Edge {
    to: usize,
    cost: u64,
    label: String,
}

struct Graph {
    nodes: Vec<NodeAttr>,
    adj: Vec<Vec<Edge>>,
    undir: Vec<Vec<usize>>,
    name_to_id: Map<String, usize>,
}

#[derive(Clone, Copy)]
struct HeapItem {
    dist: u64,
    node: usize,
}

struct CompStats {
    id: u64,
    size: u64,
    total_weight: u64,
    tag_count: u64,
    zones: Map<String, u64>,
}

#[inline]
fn next(s: &mut u64) -> u64 {
    *s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    *s >> 33
}

fn fnv1a(s: &str) -> u64 {
    let b = s.as_bytes();
    let mut h = 14695981039346656037u64;
    for &byte in b {
        h = (h ^ byte as u64).wrapping_mul(1099511628211u64);
    }
    h ^ (b.len() as u64)
}

fn heap_push(h: &mut Vec<HeapItem>, dist: u64, node: usize) {
    h.push(HeapItem { dist, node });
    let mut i = h.len() - 1;
    while i > 0 {
        let p = (i - 1) / 2;
        if h[i].dist < h[p].dist {
            h.swap(i, p);
            i = p;
        } else {
            break;
        }
    }
}

fn heap_pop(h: &mut Vec<HeapItem>) -> Option<HeapItem> {
    let n = h.len();
    if n == 0 {
        return None;
    }
    if n == 1 {
        return h.pop();
    }
    h.swap(0, n - 1);
    let top = h.pop();
    let m = h.len();
    let mut i = 0usize;
    loop {
        let l = 2 * i + 1;
        let r = l + 1;
        let mut best = i;
        if l < m && h[l].dist < h[best].dist {
            best = l;
        }
        if r < m && h[r].dist < h[best].dist {
            best = r;
        }
        if best == i {
            break;
        }
        h.swap(i, best);
        i = best;
    }
    top
}

fn build_graph(n: usize, edge_factor: usize) -> Graph {
    let mut s = 314159u64;
    let zones = ["us-e", "us-w", "eu-c", "ap-n", "ap-s"];
    let kinds = ["api", "db", "cache", "worker"];
    let labels = ["rpc", "sync", "repl", "evt"];
    let mut nodes = Vec::new();
    let mut adj = Vec::new();
    let mut undir = Vec::new();
    let mut name_to_id = new_map();

    for i in 0..n {
        let r1 = next(&mut s);
        let r2 = next(&mut s);
        let z = zones[(r1 % 5) as usize];
        let k = kinds[(r2 % 4) as usize];
        let name = format!("n-{}-{}", z, i);
        let mut tags = Vec::new();
        tags.push(format!("tier-{}", r1 % 3));
        if r2 % 2 == 0 {
            tags.push(format!("grp-{}", r2 % 16));
        }
        name_to_id.insert(name.clone(), i);
        nodes.push(NodeAttr {
            name,
            zone: z.to_string(),
            kind: k.to_string(),
            weight: (r1 % 100) + 1,
            tags,
        });
        adj.push(Vec::new());
        undir.push(Vec::new());
    }

    let cluster_size = 500usize;
    let total_edges = n * edge_factor;
    for _ in 0..total_edges {
        let r1 = next(&mut s);
        let r2 = next(&mut s);
        let r3 = next(&mut s);
        let u = (r1 as usize) % n;
        let base = (u / cluster_size) * cluster_size;
        let v = if r3 % 15 == 0 {
            (r2 as usize) % n
        } else {
            let span = if base + cluster_size <= n { cluster_size } else { n - base };
            base + ((r2 as usize) % span)
        };
        if u == v {
            continue;
        }
        if let (Some(&uid), Some(&vid)) = (name_to_id.get(&nodes[u].name), name_to_id.get(&nodes[v].name)) {
            let cost = (r3 % 40) + 1;
            let lbl = labels[((r3 >> 5) % 4) as usize].to_string();
            adj[uid].push(Edge { to: vid, cost, label: lbl });
            undir[uid].push(vid);
            undir[vid].push(uid);
        }
    }

    Graph { nodes, adj, undir, name_to_id }
}

fn analyze_components(g: &Graph) -> u64 {
    let n = g.nodes.len();
    let mut visited = vec![0u8; n];
    let mut comps = Vec::new();
    let mut cid = 0u64;

    for start in 0..n {
        if visited[start] != 0 {
            continue;
        }
        visited[start] = 1;
        let mut queue = vec![start];
        let mut head = 0usize;
        let mut size = 0u64;
        let mut weight = 0u64;
        let mut tag_count = 0u64;
        let mut zmap: Map<String, u64> = new_map();

        while head < queue.len() {
            let u = queue[head];
            head += 1;
            size += 1;
            let attr = &g.nodes[u];
            weight += attr.weight;
            tag_count += attr.tags.len() as u64;
            if let Some(c) = zmap.get_mut(&attr.zone) {
                *c += 1;
            } else {
                zmap.insert(attr.zone.clone(), 1);
            }
            for &nb in &g.undir[u] {
                if visited[nb] == 0 {
                    visited[nb] = 1;
                    queue.push(nb);
                }
            }
        }
        comps.push(CompStats { id: cid, size, total_weight: weight, tag_count, zones: zmap });
        cid += 1;
    }

    comps.sort_by(|a, b| {
        b.size
            .cmp(&a.size)
            .then_with(|| b.total_weight.cmp(&a.total_weight))
            .then_with(|| a.id.cmp(&b.id))
    });

    let mut summary = String::new();
    for c in comps.iter().take(12) {
        let _ = writeln!(summary, "c{}:s={},w={},t={},z={}", c.id, c.size, c.total_weight, c.tag_count, c.zones.len());
    }
    fnv1a(&summary).wrapping_add(comps.len() as u64)
}

fn shortest_paths(g: &Graph, num_sources: usize) -> u64 {
    let n = g.nodes.len();
    let inf = 1_000_000_000_000u64;
    let mut acc = 0u64;
    let mut trace = String::new();
    let stride = if n > num_sources { n / num_sources } else { 1 };

    for s_idx in 0..num_sources {
        let src_guess = (s_idx * stride) % n;
        let Some(&src) = g.name_to_id.get(&g.nodes[src_guess].name) else { continue };
        let mut dist = vec![inf; n];
        let mut prev = vec![n; n];
        dist[src] = 0;
        let mut heap = Vec::new();
        heap_push(&mut heap, 0, src);

        while let Some(item) = heap_pop(&mut heap) {
            if item.dist > dist[item.node] {
                continue;
            }
            let u = item.node;
            let u_zone = &g.nodes[u].zone;
            for e in &g.adj[u] {
                let v = e.to;
                let v_node = &g.nodes[v];
                let z_pen = if u_zone == &v_node.zone { 0u64 } else { 5u64 };
                let nd = item.dist + e.cost + (v_node.weight % 17) + z_pen;
                if nd < dist[v] {
                    dist[v] = nd;
                    prev[v] = u;
                    heap_push(&mut heap, nd, v);
                }
            }
        }

        let mut reachable = 0u64;
        let mut dsum = 0u64;
        for &d in &dist {
            if d < inf {
                reachable += 1;
                dsum = dsum.wrapping_add(d);
            }
        }
        acc = acc.wrapping_add(dsum ^ reachable.wrapping_mul(131));

        let tgt = (src + 137) % n;
        if dist[tgt] < inf {
            let mut cur = tgt;
            let mut hops = 0u64;
            while cur != n && hops < 8 {
                if hops > 0 {
                    trace.push_str("<-");
                }
                trace.push_str(&g.nodes[cur].name);
                if cur == src {
                    break;
                }
                cur = prev[cur];
                hops += 1;
            }
            let _ = writeln!(trace, ":{}", dist[tgt]);
        }
    }
    acc ^ fnv1a(&trace)
}

fn main() {
    let mode = env::args().nth(1).unwrap_or_else(|| "default".to_string());
    let dense = mode == "dense";
    let n = if dense { 6000 } else { 10000 };
    let ef = if dense { 10 } else { 5 };
    let sources = if dense { 16 } else { 20 };
    let reps = 6u64;
    let start = Instant::now();
    let mut digest = 0u64;
    for _ in 0..reps {
        let g = build_graph(n, ef);
        let c = analyze_components(&g);
        let sp = shortest_paths(&g, sources);
        digest = digest.wrapping_add(c ^ sp);
    }
    let ns = start.elapsed().as_nanos();
    println!("{{\"mode\":\"{}\",\"digest\":\"{}\",\"kernel_ns\":{}}}", mode, digest, ns);
}
