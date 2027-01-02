use std::env;
use std::future::Future;
use std::pin::Pin;
use std::process;
use std::sync::Arc;
use std::time::Instant;
use tokio::runtime::Builder;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinSet;

const STOP: u64 = u64::MAX;

struct BenchOut {
    ops: u64,
    digest: u64,
    elapsed_ns: u64,
    latency: Option<(u64, u64, u64)>,
}

#[inline]
fn mix64(x: u64) -> u64 {
    x.wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407)
        ^ (x >> 17)
}

#[inline]
fn fnv_work(seed: u64, iters: u64) -> u64 {
    let mut h = seed ^ 14695981039346656037;
    for i in 0..iters {
        h = (h ^ (i + 1)).wrapping_mul(1099511628211);
    }
    h
}

fn percentile_stats(mut lat: Vec<u64>) -> (u64, u64, u64) {
    if lat.is_empty() {
        return (0, 0, 0);
    }
    lat.sort_unstable();
    let n = lat.len();
    (lat[(n * 50) / 100], lat[(n * 99) / 100], lat[(n * 999) / 1000])
}

fn skynet_node(num: u64, size: u64) -> Pin<Box<dyn Future<Output = u64> + Send>> {
    Box::pin(async move {
        if size <= 1 {
            return num;
        }
        let sub = size / 10;
        let mut children = Vec::with_capacity(10);
        for i in 0..10u64 {
            children.push(tokio::spawn(skynet_node(num + i * sub, sub)));
        }
        let mut sum = 0u64;
        for h in children {
            sum += h.await.unwrap();
        }
        sum
    })
}

async fn skynet_100k_1c(rounds: u64) -> BenchOut {
    let mut digest = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let got = skynet_node(0, 100_000).await;
        assert_eq!(got, 4_999_950_000);
        digest = digest.wrapping_add(got);
    }
    BenchOut {
        ops: rounds * 111_110,
        digest,
        elapsed_ns: start.elapsed().as_nanos() as u64,
        latency: None,
    }
}

fn fib_node(n: u64) -> Pin<Box<dyn Future<Output = u64> + Send>> {
    Box::pin(async move {
        if n < 2 {
            return n;
        }
        let h = tokio::spawn(fib_node(n - 1));
        let y = fib_node(n - 2).await;
        let x = h.await.unwrap();
        x + y
    })
}

async fn fib_fork_join_1c(rounds: u64) -> BenchOut {
    let mut digest = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let got = fib_node(21).await;
        assert_eq!(got, 10_946);
        digest = digest.wrapping_add(got);
    }
    BenchOut {
        ops: rounds * 17_710,
        digest,
        elapsed_ns: start.elapsed().as_nanos() as u64,
        latency: None,
    }
}

async fn spawn_many_batch_4c(rounds: u64) -> BenchOut {
    let count = 4096u64;
    let mut digest = 0u64;
    let mut jobs = Vec::with_capacity(count as usize);
    let start = Instant::now();
    for r in 0..rounds {
        let base = r * count;
        for i in 0..count {
            jobs.push(tokio::spawn(async move { mix64(base + i) }));
        }
        for h in jobs.drain(..) {
            digest = digest.wrapping_add(h.await.unwrap());
        }
    }
    BenchOut {
        ops: rounds * count,
        digest,
        elapsed_ns: start.elapsed().as_nanos() as u64,
        latency: None,
    }
}

async fn actor_ping_pong(rounds: u64, iters: u64) -> BenchOut {
    let mut lat = Vec::with_capacity((rounds * iters) as usize);
    let mut digest = 0u64;
    let origin = Instant::now();
    for r in 0..rounds {
        let (ping_tx, mut ping_rx) = mpsc::channel::<u64>(1);
        let (pong_tx, mut pong_rx) = mpsc::channel::<u64>(1);
        let peer = tokio::spawn(async move {
            let mut seen = 0u64;
            for _ in 0..iters {
                let v = ping_rx.recv().await.unwrap();
                pong_tx.send(v + 1).await.unwrap();
                seen += 1;
            }
            seen
        });
        let base = r * iters;
        for i in 0..iters {
            let t0 = origin.elapsed().as_nanos() as u64;
            ping_tx.send(base + i).await.unwrap();
            let reply = pong_rx.recv().await.unwrap();
            lat.push(origin.elapsed().as_nanos() as u64 - t0);
            digest = digest.wrapping_add(reply);
        }
        assert_eq!(peer.await.unwrap(), iters);
    }
    let elapsed_ns = origin.elapsed().as_nanos() as u64;
    BenchOut {
        ops: rounds * iters,
        digest,
        elapsed_ns,
        latency: Some(percentile_stats(lat)),
    }
}

async fn actor_thread_ring_1c(rounds: u64) -> BenchOut {
    let ring_size = 503usize;
    let hops = 50_307u64;
    let mut digest = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let mut txs = Vec::with_capacity(ring_size);
        let mut rxs = Vec::with_capacity(ring_size);
        for _ in 0..ring_size {
            let (tx, rx) = mpsc::channel::<u64>(1);
            txs.push(tx);
            rxs.push(rx);
        }
        let entry = txs[0].clone();
        txs.rotate_left(1);
        let mut nodes = Vec::with_capacity(ring_size);
        for (id, (mut rx, next)) in rxs.into_iter().zip(txs.into_iter()).enumerate() {
            let id = id as u64;
            nodes.push(tokio::spawn(async move {
                loop {
                    let v = rx.recv().await.unwrap();
                    if v == STOP {
                        let _ = next.send(STOP).await;
                        return 0u64;
                    }
                    if v == 0 {
                        let _ = next.send(STOP).await;
                        return id + 1;
                    }
                    next.send(v - 1).await.unwrap();
                }
            }));
        }
        entry.send(hops).await.unwrap();
        let mut winner = 0u64;
        for h in nodes {
            winner += h.await.unwrap();
        }
        let want = (hops % (ring_size as u64)) + 1;
        assert_eq!(winner, want);
        digest = digest.wrapping_add((winner << 32) ^ hops);
    }
    BenchOut {
        ops: rounds * hops,
        digest,
        elapsed_ns: start.elapsed().as_nanos() as u64,
        latency: None,
    }
}

async fn actor_counting_4c(rounds: u64) -> BenchOut {
    let producers = 4u64;
    let per_prod = 25_000u64;
    let total = producers * per_prod;
    let mut digest = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let (tx, mut rx) = mpsc::channel::<u64>(64);
        let counter = tokio::spawn(async move {
            let mut sum = 0u64;
            for _ in 0..total {
                sum = sum.wrapping_add(rx.recv().await.unwrap());
            }
            sum
        });
        let mut prods = Vec::with_capacity(producers as usize);
        for p in 0..producers {
            let tx = tx.clone();
            prods.push(tokio::spawn(async move {
                let base = p * 100_000;
                for i in 0..per_prod {
                    tx.send(base + i + 1).await.unwrap();
                }
            }));
        }
        drop(tx);
        for h in prods {
            h.await.unwrap();
        }
        let sum = counter.await.unwrap();
        digest = digest.wrapping_add(sum);
    }
    BenchOut {
        ops: rounds * total,
        digest,
        elapsed_ns: start.elapsed().as_nanos() as u64,
        latency: None,
    }
}

async fn par_map_bounded_4c(rounds: u64) -> BenchOut {
    let count = 4096usize;
    let width = 32usize;
    let mut digest = 0u64;
    let start = Instant::now();
    for r in 0..rounds {
        let base = r * (count as u64);
        let mut out = vec![0u64; count];
        let mut set = JoinSet::new();
        let mut next = 0usize;
        while next < width && next < count {
            let idx = next;
            set.spawn(async move { (idx, fnv_work(base + idx as u64, 64)) });
            next += 1;
        }
        while let Some(res) = set.join_next().await {
            let (idx, val) = res.unwrap();
            out[idx] = val;
            if next < count {
                let i = next;
                set.spawn(async move { (i, fnv_work(base + i as u64, 64)) });
                next += 1;
            }
        }
        for v in out {
            digest = digest.wrapping_mul(1315423911).wrapping_add(v);
        }
    }
    BenchOut {
        ops: rounds * (count as u64),
        digest,
        elapsed_ns: start.elapsed().as_nanos() as u64,
        latency: None,
    }
}

async fn pipeline_linear_4c(rounds: u64) -> BenchOut {
    let count = 20_000u64;
    let mut digest = 0u64;
    let start = Instant::now();
    for r in 0..rounds {
        let (tx0, mut rx0) = mpsc::channel::<[u64; 8]>(16);
        let (tx1, mut rx1) = mpsc::channel::<[u64; 8]>(16);
        let (tx2, mut rx2) = mpsc::channel::<[u64; 8]>(16);
        let s1 = tokio::spawn(async move {
            for _ in 0..count {
                let mut pkt = rx0.recv().await.unwrap();
                for j in 0..8 {
                    pkt[j] = pkt[j].wrapping_add(j as u64 + 1) ^ (pkt[j] >> 7);
                }
                tx1.send(pkt).await.unwrap();
            }
        });
        let s2 = tokio::spawn(async move {
            for _ in 0..count {
                let mut pkt = rx1.recv().await.unwrap();
                let first = pkt[0];
                for j in 0..7 {
                    pkt[j] = pkt[j].wrapping_add(pkt[j + 1]);
                }
                pkt[7] ^= first;
                tx2.send(pkt).await.unwrap();
            }
        });
        let sink = tokio::spawn(async move {
            let mut sum = 0u64;
            for _ in 0..count {
                let pkt = rx2.recv().await.unwrap();
                sum = sum.wrapping_add(pkt[0] ^ pkt[7]);
            }
            sum
        });
        let base = r * count;
        for i in 0..count {
            let v = base + i + 1;
            let pkt = [
                v,
                v.wrapping_mul(3),
                v.wrapping_mul(5),
                v.wrapping_mul(7),
                v.wrapping_mul(11),
                v.wrapping_mul(13),
                v.wrapping_mul(17),
                v.wrapping_mul(19),
            ];
            tx0.send(pkt).await.unwrap();
        }
        drop(tx0);
        s1.await.unwrap();
        s2.await.unwrap();
        digest = digest.wrapping_add(sink.await.unwrap());
    }
    BenchOut {
        ops: rounds * count,
        digest,
        elapsed_ns: start.elapsed().as_nanos() as u64,
        latency: None,
    }
}

async fn parked_tasks_10k_1c(rounds: u64) -> BenchOut {
    let count = 10_000u64;
    let mut digest = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let (ready_tx, mut ready_rx) = mpsc::channel::<u64>(count as usize);
        let (gate_tx, mut gate_rx) = mpsc::channel::<u64>(1);
        gate_tx.send(0).await.unwrap();
        let mut jobs = Vec::with_capacity(count as usize);
        for i in 0..count {
            let id = i + 1;
            let rtx = ready_tx.clone();
            let gtx = gate_tx.clone();
            jobs.push(tokio::spawn(async move {
                rtx.send(1).await.unwrap();
                gtx.send(id).await.unwrap();
                id
            }));
        }
        drop(ready_tx);
        drop(gate_tx);
        for _ in 0..count {
            ready_rx.recv().await.unwrap();
        }
        assert_eq!(gate_rx.recv().await.unwrap(), 0);
        let mut sum = 0u64;
        for _ in 0..count {
            sum = sum.wrapping_add(gate_rx.recv().await.unwrap());
        }
        let mut joined_sum = 0u64;
        for h in jobs {
            joined_sum = joined_sum.wrapping_add(h.await.unwrap());
        }
        assert_eq!(sum, 50_005_000);
        assert_eq!(joined_sum, 50_005_000);
        digest = digest.wrapping_add(sum);
    }
    BenchOut {
        ops: rounds * count,
        digest,
        elapsed_ns: start.elapsed().as_nanos() as u64,
        latency: None,
    }
}

async fn fib_fork_join_4c(rounds: u64) -> BenchOut {
    let mut digest = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let got = fib_node(16).await;
        assert_eq!(got, 987);
        digest = digest.wrapping_add(got);
    }
    BenchOut {
        ops: rounds * 1596,
        digest,
        elapsed_ns: start.elapsed().as_nanos() as u64,
        latency: None,
    }
}

fn nqueens_seq(n: u64, row: u64, cols: u64, d1: u64, d2: u64) -> u64 {
    if row == n {
        return 1;
    }
    let mask = (1u64 << n) - 1;
    let mut avail = mask & !(cols | d1 | d2);
    let mut count = 0u64;
    while avail != 0 {
        let bit = avail & avail.wrapping_neg();
        avail ^= bit;
        count += nqueens_seq(n, row + 1, cols | bit, (d1 | bit) << 1, (d2 | bit) >> 1);
    }
    count
}

fn nqueens_par(
    n: u64,
    row: u64,
    cols: u64,
    d1: u64,
    d2: u64,
) -> Pin<Box<dyn Future<Output = u64> + Send>> {
    Box::pin(async move {
        if row >= 2 {
            return nqueens_seq(n, row, cols, d1, d2);
        }
        let mask = (1u64 << n) - 1;
        let mut avail = mask & !(cols | d1 | d2);
        let mut jobs = Vec::with_capacity(n as usize);
        while avail != 0 {
            let bit = avail & avail.wrapping_neg();
            avail ^= bit;
            jobs.push(tokio::spawn(nqueens_par(
                n,
                row + 1,
                cols | bit,
                (d1 | bit) << 1,
                (d2 | bit) >> 1,
            )));
        }
        let mut total = 0u64;
        for h in jobs {
            total += h.await.unwrap();
        }
        total
    })
}

async fn nqueens_fork_join_4c(rounds: u64) -> BenchOut {
    let mut digest = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let got = nqueens_par(11, 0, 0, 0, 0).await;
        assert_eq!(got, 2680);
        digest = digest.wrapping_add(got);
    }
    BenchOut {
        ops: rounds * 2680,
        digest,
        elapsed_ns: start.elapsed().as_nanos() as u64,
        latency: None,
    }
}

#[inline]
fn splitmix64(x: u64) -> u64 {
    let mut z = x.wrapping_add(11400714819323198485);
    z = (z ^ (z >> 30)).wrapping_mul(13787848793156543929);
    z = (z ^ (z >> 27)).wrapping_mul(10723151780598845931);
    z ^ (z >> 31)
}

#[inline]
fn uts_children(seed: u64, depth: u64, max_depth: u64) -> u64 {
    if depth >= max_depth {
        return 0;
    }
    if depth == 0 {
        return 4;
    }
    let r = splitmix64(seed) & 15;
    if r < 6 {
        0
    } else if r < 11 {
        2
    } else if r < 14 {
        3
    } else {
        5
    }
}

fn uts_seq(seed: u64, depth: u64, max_depth: u64) -> u64 {
    let k = uts_children(seed, depth, max_depth);
    let mut total = 1u64;
    for i in 0..k {
        let child_seed = splitmix64(seed ^ (i + 1).wrapping_mul(11400714819323198485));
        total += uts_seq(child_seed, depth + 1, max_depth);
    }
    total
}

fn uts_par(
    seed: u64,
    depth: u64,
    max_depth: u64,
) -> Pin<Box<dyn Future<Output = u64> + Send>> {
    Box::pin(async move {
        if depth >= 5 {
            return uts_seq(seed, depth, max_depth);
        }
        let k = uts_children(seed, depth, max_depth);
        if k == 0 {
            return 1;
        }
        let mut jobs = Vec::with_capacity(k as usize);
        for i in 0..k {
            let child_seed = splitmix64(seed ^ (i + 1).wrapping_mul(11400714819323198485));
            jobs.push(tokio::spawn(uts_par(child_seed, depth + 1, max_depth)));
        }
        let mut total = 1u64;
        for h in jobs {
            total += h.await.unwrap();
        }
        total
    })
}

async fn uts_uneven_tree_4c(rounds: u64) -> BenchOut {
    let mut digest = 0u64;
    let mut nodes = 0u64;
    let start = Instant::now();
    for r in 0..rounds {
        let got = uts_par(42 + r * 7, 0, 14).await;
        nodes += got;
        digest = digest.wrapping_mul(1315423911).wrapping_add(got);
    }
    BenchOut {
        ops: nodes,
        digest,
        elapsed_ns: start.elapsed().as_nanos() as u64,
        latency: None,
    }
}

async fn dag_wavefront_4c(rounds: u64) -> BenchOut {
    let n = 16usize;
    let mut digest = 0u64;
    let start = Instant::now();
    for r in 0..rounds {
        let mut txs: Vec<Option<mpsc::Sender<(bool, u64)>>> = vec![None; n * n];
        let mut rxs: Vec<Option<mpsc::Receiver<(bool, u64)>>> = Vec::with_capacity(n * n);
        for idx in 0..(n * n) {
            let (tx, rx) = mpsc::channel::<(bool, u64)>(2);
            txs[idx] = Some(tx);
            rxs.push(Some(rx));
        }
        let mut jobs = Vec::with_capacity(n * n);
        for i in (0..n).rev() {
            for j in (0..n).rev() {
                let down_tx = if i + 1 < n {
                    txs[(i + 1) * n + j].clone()
                } else {
                    None
                };
                let right_tx = if j + 1 < n {
                    txs[i * n + (j + 1)].clone()
                } else {
                    None
                };
                let mut in_rx = rxs[i * n + j].take().unwrap();
                let ii = i as u64;
                let jj = j as u64;
                let seed = r + 1;
                jobs.push(tokio::spawn(async move {
                    let expected = (if ii > 0 { 1 } else { 0 }) + (if jj > 0 { 1 } else { 0 });
                    let mut up_val = seed;
                    let mut left_val = seed ^ 2654435761u64;
                    for _ in 0..expected {
                        let (from_up, val) = in_rx.recv().await.unwrap();
                        if from_up {
                            up_val = val;
                        } else {
                            left_val = val;
                        }
                    }
                    let val = fnv_work((up_val ^ left_val.wrapping_mul(3)) ^ (ii * 31 + jj + 1), 128);
                    if let Some(d) = down_tx {
                        d.send((true, val)).await.unwrap();
                    }
                    if let Some(rt) = right_tx {
                        rt.send((false, val)).await.unwrap();
                    }
                    val
                }));
            }
        }
        drop(txs);
        let mut final_val = 0u64;
        for (idx, h) in jobs.into_iter().enumerate() {
            let v = h.await.unwrap();
            if idx == 0 {
                final_val = v;
            }
        }
        digest = digest.wrapping_add(final_val);
    }
    BenchOut {
        ops: rounds * (n * n) as u64,
        digest,
        elapsed_ns: start.elapsed().as_nanos() as u64,
        latency: None,
    }
}

fn reduce_node(
    start_i: u64,
    end_i: u64,
    seed: u64,
) -> Pin<Box<dyn Future<Output = u64> + Send>> {
    Box::pin(async move {
        let len = end_i - start_i;
        if len <= 8192 {
            let mut acc = 0u64;
            for i in start_i..end_i {
                acc = acc.wrapping_add(mix64(seed + i));
            }
            return acc;
        }
        let mid = start_i + len / 2;
        let left = tokio::spawn(reduce_node(start_i, mid, seed));
        let right = reduce_node(mid, end_i, seed).await;
        left.await.unwrap().wrapping_add(right)
    })
}

async fn par_reduce_tree_4c(rounds: u64) -> BenchOut {
    let n = 1_048_576u64;
    let mut digest = 0u64;
    let start = Instant::now();
    for r in 0..rounds {
        let got = reduce_node(0, n, r * n).await;
        digest = digest.wrapping_add(got);
    }
    BenchOut {
        ops: rounds * n,
        digest,
        elapsed_ns: start.elapsed().as_nanos() as u64,
        latency: None,
    }
}

fn merge_two(a: &[u64], b: &[u64]) -> Vec<u64> {
    let mut out = Vec::with_capacity(a.len() + b.len());
    let mut i = 0usize;
    let mut j = 0usize;
    while i < a.len() && j < b.len() {
        if a[i] <= b[j] {
            out.push(a[i]);
            i += 1;
        } else {
            out.push(b[j]);
            j += 1;
        }
    }
    out.extend_from_slice(&a[i..]);
    out.extend_from_slice(&b[j..]);
    out
}

fn mergesort_seq(xs: Vec<u64>) -> Vec<u64> {
    let n = xs.len();
    if n <= 1 {
        return xs;
    }
    let mid = n / 2;
    let left = xs[..mid].to_vec();
    let right = xs[mid..].to_vec();
    let sl = mergesort_seq(left);
    let sr = mergesort_seq(right);
    merge_two(&sl, &sr)
}

fn mergesort_par(xs: Vec<u64>) -> Pin<Box<dyn Future<Output = Vec<u64>> + Send>> {
    Box::pin(async move {
        let n = xs.len();
        if n <= 4096 {
            return mergesort_seq(xs);
        }
        let mid = n / 2;
        let left = xs[..mid].to_vec();
        let right = xs[mid..].to_vec();
        let lh = tokio::spawn(mergesort_par(left));
        let sr = mergesort_par(right).await;
        let sl = lh.await.unwrap();
        merge_two(&sl, &sr)
    })
}

async fn par_mergesort_4c(rounds: u64) -> BenchOut {
    let n = 65_536usize;
    let mut digest = 0u64;
    let start = Instant::now();
    for r in 0..rounds {
        let mut xs = Vec::with_capacity(n);
        for i in 0..n {
            xs.push(mix64(r * (n as u64) + i as u64));
        }
        let sorted = mergesort_par(xs).await;
        let mut prev = 0u64;
        let mut h = 0u64;
        for (i, &v) in sorted.iter().enumerate() {
            if i > 0 {
                assert!(v >= prev);
            }
            prev = v;
            h = h.wrapping_mul(1315423911).wrapping_add(v);
        }
        digest = digest.wrapping_add(h);
    }
    BenchOut {
        ops: rounds * (n as u64),
        digest,
        elapsed_ns: start.elapsed().as_nanos() as u64,
        latency: None,
    }
}

async fn par_scan_prefix_4c(rounds: u64) -> BenchOut {
    let n = 262_144u64;
    let chunks = 32u64;
    let chunk_size = n / chunks;
    let mut digest = 0u64;
    let start = Instant::now();
    for r in 0..rounds {
        let seed = r * n;
        let mut p1 = Vec::with_capacity(chunks as usize);
        for ch in 0..chunks {
            let lo = ch * chunk_size;
            let hi = lo + chunk_size;
            p1.push(tokio::spawn(async move {
                let mut s = 0u64;
                for i in lo..hi {
                    s = s.wrapping_add((mix64(seed + i) & 1023) + 1);
                }
                s
            }));
        }
        let mut offsets = Vec::with_capacity(chunks as usize);
        let mut running = 0u64;
        for h in p1 {
            offsets.push(running);
            running = running.wrapping_add(h.await.unwrap());
        }
        let mut p2 = Vec::with_capacity(chunks as usize);
        for ch in 0..chunks {
            let lo = ch * chunk_size;
            let hi = lo + chunk_size;
            let prefix = offsets[ch as usize];
            p2.push(tokio::spawn(async move {
                let mut cur = prefix;
                let mut h = 0u64;
                for i in lo..hi {
                    cur = cur.wrapping_add((mix64(seed + i) & 1023) + 1);
                    h = h.wrapping_add(cur ^ i);
                }
                h
            }));
        }
        for h in p2 {
            digest = digest.wrapping_add(h.await.unwrap());
        }
    }
    BenchOut {
        ops: rounds * n,
        digest,
        elapsed_ns: start.elapsed().as_nanos() as u64,
        latency: None,
    }
}

async fn spawn_payload_64b_4c(rounds: u64) -> BenchOut {
    let count = 2048u64;
    let mut digest = 0u64;
    let mut jobs = Vec::with_capacity(count as usize);
    let start = Instant::now();
    for r in 0..rounds {
        let base = r * count;
        for i in 0..count {
            let v = base + i + 1;
            let pkt = [v, v + 1, v + 2, v + 3, v + 4, v + 5, v + 6, v + 7];
            jobs.push(tokio::spawn(async move {
                let mut p = pkt;
                for j in 0..8usize {
                    p[j] = mix64(p[j] ^ (j as u64));
                }
                p
            }));
        }
        for h in jobs.drain(..) {
            let p = h.await.unwrap();
            digest = digest.wrapping_add(p[0] ^ p[7]);
        }
    }
    BenchOut {
        ops: rounds * count,
        digest,
        elapsed_ns: start.elapsed().as_nanos() as u64,
        latency: None,
    }
}

async fn spawn_payload_4k_owned_4c(rounds: u64) -> BenchOut {
    let count = 1024u64;
    let tmpl: Vec<u8> = (0..4096usize)
        .map(|i| ((i * 37 + 11) & 255) as u8)
        .collect();
    let mut digest = 0u64;
    let mut jobs = Vec::with_capacity(count as usize);
    let start = Instant::now();
    for r in 0..rounds {
        let base = r * count;
        for i in 0..count {
            let mut b = tmpl.clone();
            let tag = base + i;
            jobs.push(tokio::spawn(async move {
                for k in 0..8usize {
                    let idx = k * 512;
                    b[idx] = ((b[idx] as u64 ^ (tag + k as u64)) & 255) as u8;
                }
                b
            }));
        }
        for h in jobs.drain(..) {
            let b = h.await.unwrap();
            let mut acc = 0u64;
            for k in 0..8usize {
                acc = acc.wrapping_mul(131).wrapping_add(b[k * 512] as u64);
            }
            digest = digest.wrapping_add(acc);
        }
    }
    BenchOut {
        ops: rounds * count,
        digest,
        elapsed_ns: start.elapsed().as_nanos() as u64,
        latency: None,
    }
}

async fn spawn_payload_4k_shared_4c(rounds: u64) -> BenchOut {
    let count = 2048u64;
    let raw: Vec<u8> = (0..4096usize)
        .map(|i| ((i * 37 + 11) & 255) as u8)
        .collect();
    let sh = Arc::new(raw);
    let mut digest = 0u64;
    let mut jobs = Vec::with_capacity(count as usize);
    let start = Instant::now();
    for r in 0..rounds {
        let base = r * count;
        for i in 0..count {
            let s = Arc::clone(&sh);
            let tag = base + i;
            jobs.push(tokio::spawn(async move {
                let mut acc = tag;
                for k in 0..64usize {
                    acc = acc.wrapping_mul(131).wrapping_add(s[k * 64] as u64);
                }
                acc
            }));
        }
        for h in jobs.drain(..) {
            digest = digest.wrapping_add(h.await.unwrap());
        }
    }
    BenchOut {
        ops: rounds * count,
        digest,
        elapsed_ns: start.elapsed().as_nanos() as u64,
        latency: None,
    }
}

async fn spawn_remote_busy_4c(rounds: u64) -> BenchOut {
    let count = 2048u64;
    let mut digest = 0u64;
    let mut jobs = Vec::with_capacity(count as usize);
    let start = Instant::now();
    for r in 0..rounds {
        let b1 = tokio::spawn(async move { fnv_work(r + 101, 200_000) });
        let b2 = tokio::spawn(async move { fnv_work(r + 202, 200_000) });
        let base = r * count;
        for i in 0..count {
            jobs.push(tokio::spawn(async move { mix64(base + i) }));
        }
        for h in jobs.drain(..) {
            digest = digest.wrapping_add(h.await.unwrap());
        }
        digest = digest.wrapping_add(b1.await.unwrap());
        digest = digest.wrapping_add(b2.await.unwrap());
    }
    BenchOut {
        ops: rounds * count,
        digest,
        elapsed_ns: start.elapsed().as_nanos() as u64,
        latency: None,
    }
}

async fn join_ready_batch_1c(rounds: u64) -> BenchOut {
    let count = 4096u64;
    let mut digest = 0u64;
    let mut jobs = Vec::with_capacity(count as usize);
    let start = Instant::now();
    for r in 0..rounds {
        let (done_tx, mut done_rx) = mpsc::channel::<u64>(count as usize);
        let base = r * count;
        for i in 0..count {
            let tx = done_tx.clone();
            let x = base + i;
            jobs.push(tokio::spawn(async move {
                let v = mix64(x);
                tx.send(1).await.unwrap();
                v
            }));
        }
        drop(done_tx);
        for _ in 0..count {
            done_rx.recv().await.unwrap();
        }
        for h in jobs.drain(..) {
            digest = digest.wrapping_add(h.await.unwrap());
        }
    }
    BenchOut {
        ops: rounds * count,
        digest,
        elapsed_ns: start.elapsed().as_nanos() as u64,
        latency: None,
    }
}

async fn taskset_unordered_4c(rounds: u64) -> BenchOut {
    let count = 2048u64;
    let width = 32usize;
    let mut digest = 0u64;
    let start = Instant::now();
    for r in 0..rounds {
        let base = r * count;
        let mut set = JoinSet::new();
        let mut next_i = 0u64;
        let mut done = 0u64;
        while done < count {
            while next_i < count && set.len() < width {
                let idx = next_i;
                let iters = ((idx & 15) + 1) * 32;
                set.spawn(async move { fnv_work(base + idx, iters) });
                next_i += 1;
            }
            let val = set.join_next().await.unwrap().unwrap();
            digest = digest.wrapping_add(val);
            done += 1;
        }
    }
    BenchOut {
        ops: rounds * count,
        digest,
        elapsed_ns: start.elapsed().as_nanos() as u64,
        latency: None,
    }
}

fn chain_step(rem: u64, v: u64) -> Pin<Box<dyn Future<Output = u64> + Send>> {
    Box::pin(async move {
        let next_v = mix64(v);
        if rem == 0 {
            return next_v;
        }
        tokio::spawn(chain_step(rem - 1, next_v)).await.unwrap()
    })
}

async fn spawn_chain_1c(rounds: u64) -> BenchOut {
    let chains = 16u64;
    let depth = 256u64;
    let mut digest = 0u64;
    let start = Instant::now();
    for r in 0..rounds {
        for k in 0..chains {
            let v = chain_step(depth, r * chains + k + 1).await;
            digest = digest.wrapping_add(v);
        }
    }
    BenchOut {
        ops: rounds * chains * depth,
        digest,
        elapsed_ns: start.elapsed().as_nanos() as u64,
        latency: None,
    }
}

struct RpcReq {
    key: u64,
    delta: u64,
    reply: oneshot::Sender<u64>,
}

async fn actor_stateful_rpc(rounds: u64) -> BenchOut {
    let clients = 4u64;
    let per_client = 2500u64;
    let total = clients * per_client;
    let mut all_lat = Vec::with_capacity((rounds * total) as usize);
    let mut digest = 0u64;
    let origin = Instant::now();
    for r in 0..rounds {
        let (srv_tx, mut srv_rx) = mpsc::channel::<RpcReq>(64);
        let srv = tokio::spawn(async move {
            let mut table: Vec<u64> = (1..=256u64).collect();
            let mut served = 0u64;
            for _ in 0..total {
                let req = srv_rx.recv().await.unwrap();
                let idx = (req.key & 255) as usize;
                let next = mix64(table[idx] ^ req.delta);
                table[idx] = next;
                req.reply.send(next).unwrap();
                served += 1;
            }
            served
        });
        let mut jobs = Vec::with_capacity(clients as usize);
        for cid in 0..clients {
            let tx = srv_tx.clone();
            let round_base = r * 1_000_000;
            jobs.push(tokio::spawn(async move {
                let mut lat = Vec::with_capacity(per_client as usize);
                let mut acc = 0u64;
                for i in 0..per_client {
                    let (rtx, rrx) = oneshot::channel::<u64>();
                    let key = cid * 64 + (i & 63);
                    let delta = round_base + cid * 100_000 + i + 1;
                    let t0 = origin.elapsed().as_nanos() as u64;
                    tx.send(RpcReq { key, delta, reply: rtx }).await.unwrap();
                    let v = rrx.await.unwrap();
                    lat.push(origin.elapsed().as_nanos() as u64 - t0);
                    acc = acc.wrapping_add(v);
                }
                (acc, lat)
            }));
        }
        drop(srv_tx);
        for h in jobs {
            let (acc, lats) = h.await.unwrap();
            digest = digest.wrapping_add(acc);
            all_lat.extend_from_slice(&lats);
        }
        assert_eq!(srv.await.unwrap(), total);
    }
    let elapsed_ns = origin.elapsed().as_nanos() as u64;
    BenchOut {
        ops: rounds * total,
        digest,
        elapsed_ns,
        latency: Some(percentile_stats(all_lat)),
    }
}

#[derive(Clone, Copy)]
struct BigMsg {
    kind: u64,
    from_id: u64,
    tag: u64,
}

async fn actor_all_to_all_big_4c(rounds: u64) -> BenchOut {
    let n_actors = 32usize;
    let pings = 250u64;
    let mut digest = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let mut txs = Vec::with_capacity(n_actors);
        let mut rxs = Vec::with_capacity(n_actors);
        for _ in 0..n_actors {
            let (tx, rx) = mpsc::channel::<BigMsg>(64);
            txs.push(tx);
            rxs.push(rx);
        }
        let peers = Arc::new(txs);
        let (done_tx, mut done_rx) = mpsc::channel::<u64>(n_actors);
        let mut jobs = Vec::with_capacity(n_actors);
        for (id, mut rx) in rxs.into_iter().enumerate() {
            let id_u = id as u64;
            let n_u = n_actors as u64;
            let peers = Arc::clone(&peers);
            let done_tx = done_tx.clone();
            jobs.push(tokio::spawn(async move {
                let mut sent = 0u64;
                let mut acc = 0u64;
                let mut finished_sent = false;
                if pings > 0 {
                    let target = ((id_u + 1) % n_u) as usize;
                    let tag = id_u * 1000 + sent;
                    peers[target]
                        .send(BigMsg { kind: 1, from_id: id_u, tag })
                        .await
                        .unwrap();
                    sent += 1;
                }
                loop {
                    let m = rx.recv().await.unwrap();
                    if m.kind == 0 {
                        return acc;
                    }
                    if m.kind == 1 {
                        let reply_val = mix64(m.tag ^ id_u);
                        peers[m.from_id as usize]
                            .send(BigMsg { kind: 2, from_id: id_u, tag: reply_val })
                            .await
                            .unwrap();
                    } else {
                        acc = acc.wrapping_add(m.tag);
                        if sent < pings {
                            let target = ((id_u + sent * 7 + 1) % n_u) as usize;
                            let tag = id_u * 1000 + sent;
                            peers[target]
                                .send(BigMsg { kind: 1, from_id: id_u, tag })
                                .await
                                .unwrap();
                            sent += 1;
                        } else if !finished_sent {
                            finished_sent = true;
                            done_tx.send(id_u).await.unwrap();
                        }
                    }
                }
            }));
        }
        drop(done_tx);
        for _ in 0..n_actors {
            done_rx.recv().await.unwrap();
        }
        for tx in peers.iter() {
            tx.send(BigMsg { kind: 0, from_id: 0, tag: 0 }).await.unwrap();
        }
        for h in jobs {
            digest = digest.wrapping_add(h.await.unwrap());
        }
    }
    BenchOut {
        ops: rounds * (n_actors as u64) * pings * 2,
        digest,
        elapsed_ns: start.elapsed().as_nanos() as u64,
        latency: None,
    }
}

#[inline]
fn chameneos_complement(c1: u64, c2: u64) -> u64 {
    if c1 == c2 {
        c1
    } else {
        3 - c1 - c2
    }
}

struct MeetReq {
    color: u64,
    reply: mpsc::Sender<(u64, u64)>,
}

async fn actor_chameneos_4c(rounds: u64) -> BenchOut {
    let meetings = 10_000u64;
    let n_creatures = 8u64;
    let mut digest = 0u64;
    let start = Instant::now();
    for _ in 0..rounds {
        let (btx, mut brx) = mpsc::channel::<MeetReq>(32);
        let broker = tokio::spawn(async move {
            let mut seq = 0u64;
            let mut waiting: Option<MeetReq> = None;
            let mut stopped = 0u64;
            while stopped < n_creatures {
                let req = brx.recv().await.unwrap();
                if seq >= meetings {
                    req.reply.send((0, 0)).await.unwrap();
                    stopped += 1;
                } else if let Some(first) = waiting.take() {
                    seq += 1;
                    first.reply.send((seq, req.color)).await.unwrap();
                    req.reply.send((seq, first.color)).await.unwrap();
                } else {
                    waiting = Some(req);
                }
            }
            seq
        });
        let mut jobs = Vec::with_capacity(n_creatures as usize);
        for i in 0..n_creatures {
            let btx = btx.clone();
            jobs.push(tokio::spawn(async move {
                let mut color = i % 3;
                let mut seq_sum = 0u64;
                let (rtx, mut rrx) = mpsc::channel::<(u64, u64)>(1);
                loop {
                    btx.send(MeetReq { color, reply: rtx.clone() }).await.unwrap();
                    let (seq, peer_color) = rrx.recv().await.unwrap();
                    if seq == 0 {
                        return seq_sum;
                    }
                    color = chameneos_complement(color, peer_color);
                    seq_sum = seq_sum.wrapping_add(seq);
                }
            }));
        }
        drop(btx);
        let mut round_sum = 0u64;
        for h in jobs {
            round_sum = round_sum.wrapping_add(h.await.unwrap());
        }
        let done_meetings = broker.await.unwrap();
        let want = meetings * (meetings + 1);
        assert_eq!(done_meetings, meetings);
        assert_eq!(round_sum, want);
        digest = digest.wrapping_add(round_sum ^ (done_meetings << 32));
    }
    BenchOut {
        ops: rounds * meetings,
        digest,
        elapsed_ns: start.elapsed().as_nanos() as u64,
        latency: None,
    }
}

async fn pipeline_fanout_fanin_4c(rounds: u64) -> BenchOut {
    let workers = 4usize;
    let per_worker = 5000u64;
    let total = (workers as u64) * per_worker;
    let mut digest = 0u64;
    let start = Instant::now();
    for r in 0..rounds {
        let (coll_tx, mut coll_rx) = mpsc::channel::<[u64; 8]>(64);
        let coll = tokio::spawn(async move {
            let mut sum = 0u64;
            for _ in 0..total {
                let pkt = coll_rx.recv().await.unwrap();
                sum = sum.wrapping_add(pkt[0] ^ pkt[7]);
            }
            sum
        });
        let mut w_txs = Vec::with_capacity(workers);
        let mut w_jobs = Vec::with_capacity(workers);
        for _ in 0..workers {
            let (tx, mut rx) = mpsc::channel::<[u64; 8]>(16);
            let out_tx = coll_tx.clone();
            w_txs.push(tx);
            w_jobs.push(tokio::spawn(async move {
                for _ in 0..per_worker {
                    let mut pkt = rx.recv().await.unwrap();
                    for j in 0..8usize {
                        pkt[j] = fnv_work(pkt[j] ^ (j as u64), 8);
                    }
                    out_tx.send(pkt).await.unwrap();
                }
            }));
        }
        drop(coll_tx);
        let base = r * total;
        for i in 0..total {
            let v = base + i + 1;
            let pkt = [
                v,
                v.wrapping_mul(3),
                v.wrapping_mul(5),
                v.wrapping_mul(7),
                v.wrapping_mul(11),
                v.wrapping_mul(13),
                v.wrapping_mul(17),
                v.wrapping_mul(19),
            ];
            w_txs[(i & 3) as usize].send(pkt).await.unwrap();
        }
        drop(w_txs);
        for h in w_jobs {
            h.await.unwrap();
        }
        digest = digest.wrapping_add(coll.await.unwrap());
    }
    BenchOut {
        ops: rounds * total,
        digest,
        elapsed_ns: start.elapsed().as_nanos() as u64,
        latency: None,
    }
}

async fn sched_hog_and_short(cores: usize, rounds: u64) -> BenchOut {
    let iters = 4000u64;
    let hogs = (cores - 1) as u64;
    let hog_iters = 2_500_000u64;
    let mut lat = Vec::with_capacity((rounds * iters) as usize);
    let mut digest = 0u64;
    let origin = Instant::now();
    for r in 0..rounds {
        let (ping_tx, mut ping_rx) = mpsc::channel::<u64>(1);
        let (pong_tx, mut pong_rx) = mpsc::channel::<u64>(1);
        let peer = tokio::spawn(async move {
            let mut seen = 0u64;
            for _ in 0..iters {
                let v = ping_rx.recv().await.unwrap();
                pong_tx.send(v + 1).await.unwrap();
                seen += 1;
            }
            seen
        });
        let mut hog_jobs = Vec::with_capacity(hogs as usize);
        for h_idx in 0..hogs {
            let seed = r * 31 + h_idx + 1;
            hog_jobs.push(tokio::spawn(async move { fnv_work(seed, hog_iters) }));
        }
        let base = r * iters;
        for i in 0..iters {
            let t0 = origin.elapsed().as_nanos() as u64;
            ping_tx.send(base + i).await.unwrap();
            let reply = pong_rx.recv().await.unwrap();
            lat.push(origin.elapsed().as_nanos() as u64 - t0);
            digest = digest.wrapping_add(reply);
        }
        assert_eq!(peer.await.unwrap(), iters);
        for hh in hog_jobs {
            digest = digest.wrapping_add(hh.await.unwrap());
        }
    }
    let elapsed_ns = origin.elapsed().as_nanos() as u64;
    BenchOut {
        ops: rounds * iters,
        digest,
        elapsed_ns,
        latency: Some(percentile_stats(lat)),
    }
}

async fn sched_blocking_beside_async_4c(rounds: u64) -> BenchOut {
    let async_count = 2048u64;
    let block_jobs = 32u64;
    let block_iters = 200_000u64;
    let mut digest = 0u64;
    let mut jobs = Vec::with_capacity(async_count as usize);
    let start = Instant::now();
    for r in 0..rounds {
        let rseed = r * 1000;
        let blocker = tokio::task::spawn_blocking(move || {
            let mut acc = 0u64;
            for j in 0..block_jobs {
                acc = acc.wrapping_add(fnv_work(rseed + j * 17 + 1, block_iters));
            }
            acc
        });
        let base = r * async_count;
        for i in 0..async_count {
            jobs.push(tokio::spawn(async move { fnv_work(base + i, 64) }));
        }
        for h in jobs.drain(..) {
            digest = digest.wrapping_add(h.await.unwrap());
        }
        digest = digest.wrapping_add(blocker.await.unwrap());
    }
    BenchOut {
        ops: rounds * (async_count + block_jobs),
        digest,
        elapsed_ns: start.elapsed().as_nanos() as u64,
        latency: None,
    }
}

async fn sched_uneven_work_steal(rounds: u64) -> BenchOut {
    let count = 2048u64;
    let mut digest = 0u64;
    let mut jobs = Vec::with_capacity(count as usize);
    let start = Instant::now();
    for r in 0..rounds {
        let base = r * count;
        for i in 0..count {
            let iters = if (i & 63) == 0 {
                4096
            } else if (i & 15) == 0 {
                512
            } else {
                16
            };
            jobs.push(tokio::spawn(async move { fnv_work(base + i, iters) }));
        }
        for h in jobs.drain(..) {
            digest = digest.wrapping_add(h.await.unwrap());
        }
    }
    BenchOut {
        ops: rounds * count,
        digest,
        elapsed_ns: start.elapsed().as_nanos() as u64,
        latency: None,
    }
}

async fn parked_tasks_n_1c(count: u64, rounds: u64) -> BenchOut {
    let mut digest = 0u64;
    let start = Instant::now();
    let want = count * (count + 1) / 2;
    for _ in 0..rounds {
        let (ready_tx, mut ready_rx) = mpsc::channel::<u64>(count as usize);
        let (gate_tx, mut gate_rx) = mpsc::channel::<u64>(1);
        gate_tx.send(0).await.unwrap();
        let mut jobs = Vec::with_capacity(count as usize);
        for i in 0..count {
            let id = i + 1;
            let rtx = ready_tx.clone();
            let gtx = gate_tx.clone();
            jobs.push(tokio::spawn(async move {
                rtx.send(1).await.unwrap();
                gtx.send(id).await.unwrap();
                id
            }));
        }
        drop(ready_tx);
        drop(gate_tx);
        for _ in 0..count {
            ready_rx.recv().await.unwrap();
        }
        assert_eq!(gate_rx.recv().await.unwrap(), 0);
        let mut sum = 0u64;
        for _ in 0..count {
            sum = sum.wrapping_add(gate_rx.recv().await.unwrap());
        }
        let mut joined_sum = 0u64;
        for h in jobs {
            joined_sum = joined_sum.wrapping_add(h.await.unwrap());
        }
        assert_eq!(sum, want);
        assert_eq!(joined_sum, want);
        digest = digest.wrapping_add(sum);
    }
    BenchOut {
        ops: rounds * count,
        digest,
        elapsed_ns: start.elapsed().as_nanos() as u64,
        latency: None,
    }
}

const KERNELS: &[(&str, usize, u64)] = &[
    ("skynet_100k_1c", 1, 1),
    ("fib_fork_join_1c", 1, 2),
    ("fib_fork_join_4c", 4, 12),
    ("nqueens_fork_join_4c", 4, 60),
    ("uts_uneven_tree_4c", 4, 48),
    ("dag_wavefront_4c", 4, 24),
    ("par_reduce_tree_4c", 4, 64),
    ("par_mergesort_4c", 4, 12),
    ("par_scan_prefix_4c", 4, 80),
    ("spawn_many_batch_2c", 2, 12),
    ("spawn_many_batch_4c", 4, 12),
    ("spawn_many_batch_8c", 8, 12),
    ("spawn_payload_64b_4c", 4, 12),
    ("spawn_payload_4k_owned_4c", 4, 10),
    ("spawn_payload_4k_shared_4c", 4, 12),
    ("spawn_remote_busy_4c", 4, 10),
    ("spawn_chain_1c", 1, 12),
    ("join_ready_batch_1c", 1, 10),
    ("taskset_unordered_4c", 4, 12),
    ("actor_ping_pong_1c", 1, 10),
    ("actor_ping_pong_2c", 2, 4),
    ("actor_thread_ring_1c", 1, 8),
    ("actor_counting_4c", 4, 12),
    ("actor_stateful_rpc_1c", 1, 8),
    ("actor_stateful_rpc_4c", 4, 8),
    ("actor_all_to_all_big_4c", 4, 12),
    ("actor_chameneos_4c", 4, 6),
    ("par_map_bounded_4c", 4, 10),
    ("pipeline_linear_4c", 4, 10),
    ("pipeline_fanout_fanin_4c", 4, 10),
    ("sched_hog_and_short_2c", 2, 6),
    ("sched_hog_and_short_4c", 4, 6),
    ("sched_blocking_beside_async_4c", 4, 8),
    ("sched_uneven_work_steal_4c", 4, 12),
    ("sched_uneven_work_steal_8c", 8, 12),
    ("parked_tasks_10k_1c", 1, 1),
    ("parked_tasks_100k_1c", 1, 1),
];

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        process::exit(2);
    }
    if args[0] == "list" {
        for (name, cores, rounds) in KERNELS {
            println!("{name}\t{cores}\t{rounds}");
        }
        return;
    }
    if args.len() < 2 {
        process::exit(2);
    }
    let rounds: u64 = args[0].parse().unwrap_or_else(|_| process::exit(2));
    if rounds == 0 {
        process::exit(2);
    }
    let name = args[1].as_str();
    let Some(&(_, cores, _)) = KERNELS.iter().find(|&&(k, _, _)| k == name) else {
        process::exit(2);
    };
    let rt = if cores == 1 {
        Builder::new_current_thread().build().unwrap()
    } else if name == "sched_blocking_beside_async_4c" {
        Builder::new_multi_thread()
            .worker_threads(3)
            .max_blocking_threads(1)
            .build()
            .unwrap()
    } else {
        Builder::new_multi_thread()
            .worker_threads(cores)
            .build()
            .unwrap()
    };
    let out = rt.block_on(async move {
        match name {
            "skynet_100k_1c" => skynet_100k_1c(rounds).await,
            "fib_fork_join_1c" => fib_fork_join_1c(rounds).await,
            "fib_fork_join_4c" => fib_fork_join_4c(rounds).await,
            "nqueens_fork_join_4c" => nqueens_fork_join_4c(rounds).await,
            "uts_uneven_tree_4c" => uts_uneven_tree_4c(rounds).await,
            "dag_wavefront_4c" => dag_wavefront_4c(rounds).await,
            "par_reduce_tree_4c" => par_reduce_tree_4c(rounds).await,
            "par_mergesort_4c" => par_mergesort_4c(rounds).await,
            "par_scan_prefix_4c" => par_scan_prefix_4c(rounds).await,
            "spawn_many_batch_2c" | "spawn_many_batch_4c" | "spawn_many_batch_8c" => {
                spawn_many_batch_4c(rounds).await
            }
            "spawn_payload_64b_4c" => spawn_payload_64b_4c(rounds).await,
            "spawn_payload_4k_owned_4c" => spawn_payload_4k_owned_4c(rounds).await,
            "spawn_payload_4k_shared_4c" => spawn_payload_4k_shared_4c(rounds).await,
            "spawn_remote_busy_4c" => spawn_remote_busy_4c(rounds).await,
            "spawn_chain_1c" => spawn_chain_1c(rounds).await,
            "join_ready_batch_1c" => join_ready_batch_1c(rounds).await,
            "taskset_unordered_4c" => taskset_unordered_4c(rounds).await,
            "actor_ping_pong_1c" => actor_ping_pong(rounds, 20_000).await,
            "actor_ping_pong_2c" => actor_ping_pong(rounds, 10_000).await,
            "actor_thread_ring_1c" => actor_thread_ring_1c(rounds).await,
            "actor_counting_4c" => actor_counting_4c(rounds).await,
            "actor_stateful_rpc_1c" | "actor_stateful_rpc_4c" => actor_stateful_rpc(rounds).await,
            "actor_all_to_all_big_4c" => actor_all_to_all_big_4c(rounds).await,
            "actor_chameneos_4c" => actor_chameneos_4c(rounds).await,
            "par_map_bounded_4c" => par_map_bounded_4c(rounds).await,
            "pipeline_linear_4c" => pipeline_linear_4c(rounds).await,
            "pipeline_fanout_fanin_4c" => pipeline_fanout_fanin_4c(rounds).await,
            "sched_hog_and_short_2c" => sched_hog_and_short(2, rounds).await,
            "sched_hog_and_short_4c" => sched_hog_and_short(4, rounds).await,
            "sched_blocking_beside_async_4c" => sched_blocking_beside_async_4c(rounds).await,
            "sched_uneven_work_steal_4c" | "sched_uneven_work_steal_8c" => {
                sched_uneven_work_steal(rounds).await
            }
            "parked_tasks_10k_1c" => parked_tasks_10k_1c(rounds).await,
            "parked_tasks_100k_1c" => parked_tasks_n_1c(100_000, rounds).await,
            "parked_tasks_1m_1c" => parked_tasks_n_1c(1_000_000, rounds).await,
            _ => unreachable!(),
        }
    });
    match out.latency {
        Some((p50, p99, p999)) => {
            println!(
                "{name}\t{cores}\t{}\t{}\t{}\t{p50}\t{p99}\t{p999}",
                out.elapsed_ns, out.ops, out.digest
            );
        }
        None => {
            println!(
                "{name}\t{cores}\t{}\t{}\t{}\t-\t-\t-",
                out.elapsed_ns, out.ops, out.digest
            );
        }
    }
}
