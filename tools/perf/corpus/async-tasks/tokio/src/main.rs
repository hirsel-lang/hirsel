use std::env;
use std::future::Future;
use std::pin::Pin;
use std::process;
use std::time::Instant;
use tokio::runtime::Builder;
use tokio::sync::mpsc;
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

const KERNELS: &[(&str, usize, u64)] = &[
    ("skynet_100k_1c", 1, 2),
    ("fib_fork_join_1c", 1, 3),
    ("spawn_many_batch_4c", 4, 20),
    ("actor_ping_pong_1c", 1, 15),
    ("actor_ping_pong_2c", 2, 15),
    ("actor_thread_ring_1c", 1, 10),
    ("actor_counting_4c", 4, 25),
    ("par_map_bounded_4c", 4, 20),
    ("pipeline_linear_4c", 4, 25),
    ("parked_tasks_10k_1c", 1, 2),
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
            "spawn_many_batch_4c" => spawn_many_batch_4c(rounds).await,
            "actor_ping_pong_1c" => actor_ping_pong(rounds, 20_000).await,
            "actor_ping_pong_2c" => actor_ping_pong(rounds, 10_000).await,
            "actor_thread_ring_1c" => actor_thread_ring_1c(rounds).await,
            "actor_counting_4c" => actor_counting_4c(rounds).await,
            "par_map_bounded_4c" => par_map_bounded_4c(rounds).await,
            "pipeline_linear_4c" => pipeline_linear_4c(rounds).await,
            "parked_tasks_10k_1c" => parked_tasks_10k_1c(rounds).await,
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
