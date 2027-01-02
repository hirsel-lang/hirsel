use std::env;
use std::process;
use std::time::{Duration, Instant};
use tokio::runtime::{Builder, Runtime};
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::JoinSet;

const TIMEOUT_SECS: u64 = 60;

struct BenchResult {
    elapsed_ns: u64,
    ops: u64,
    digest: u64,
    p50_ns: u64,
    p99_ns: u64,
    p999_ns: u64,
}

struct Case {
    name: &'static str,
    rounds: u64,
    cores: usize,
    has_latency: u64,
}

const CASES: &[Case] = &[
    Case { name: "chan_spsc_ready_word_c1", rounds: 2000, cores: 1, has_latency: 0 },
    Case { name: "chan_spsc_pingpong_word_c1", rounds: 20000, cores: 1, has_latency: 1 },
    Case { name: "chan_spsc_stream_word_c1", rounds: 4000, cores: 1, has_latency: 0 },
    Case { name: "chan_mpsc_contended_word_c1", rounds: 2000, cores: 1, has_latency: 0 },
    Case { name: "chan_oneshot_reqreply_c1", rounds: 20000, cores: 1, has_latency: 1 },
    Case { name: "chan_create_drop_c1", rounds: 50000, cores: 1, has_latency: 0 },
    Case { name: "chan_recv_timeout_ready_c1", rounds: 50000, cores: 1, has_latency: 0 },
    Case { name: "timer_cancel_before_fire_c1", rounds: 100, cores: 1, has_latency: 0 },
    Case { name: "cancel_tree_cascade_c1", rounds: 150, cores: 1, has_latency: 0 },
    Case { name: "conn_mpsc_word_c4", rounds: 2000, cores: 4, has_latency: 0 },
];

fn quantiles(samples: &mut [u64]) -> (u64, u64, u64) {
    let n = samples.len();
    if n == 0 {
        return (0, 0, 0);
    }
    samples.sort_unstable();
    let p50 = samples[(n - 1) * 50 / 100];
    let p99 = samples[(n - 1) * 99 / 100];
    let p999 = samples[(n - 1) * 999 / 1000];
    (p50, p99, p999)
}

fn make_rt(cores: usize) -> Runtime {
    if cores <= 1 {
        Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap()
    } else {
        Builder::new_multi_thread()
            .worker_threads(cores)
            .enable_time()
            .build()
            .unwrap()
    }
}

async fn run_chan_spsc_ready_word_c1(rounds: u64) -> BenchResult {
    let (tx, mut rx) = mpsc::channel::<u64>(64);
    let mut acc = 0u64;
    let t0 = Instant::now();
    for r in 0..rounds {
        let base = r * 64;
        for i in 0..64 {
            tx.send(base + i + 1).await.unwrap();
        }
        for _ in 0..64 {
            acc = acc.wrapping_add(rx.recv().await.unwrap());
        }
    }
    let elapsed = t0.elapsed().as_nanos() as u64;
    drop(tx);
    drop(rx);
    BenchResult { elapsed_ns: elapsed, ops: rounds * 64, digest: acc, p50_ns: 0, p99_ns: 0, p999_ns: 0 }
}

async fn run_chan_spsc_pingpong_word_c1(rounds: u64) -> BenchResult {
    let (a_tx, mut a_rx) = mpsc::channel::<u64>(1);
    let (b_tx, mut b_rx) = mpsc::channel::<u64>(1);
    let mut lat = Vec::with_capacity(rounds as usize);
    let worker = tokio::spawn(async move {
        for _ in 0..rounds {
            let v = a_rx.recv().await.unwrap();
            b_tx.send(v + 1).await.unwrap();
        }
    });
    let mut acc = 0u64;
    let t0 = Instant::now();
    for i in 0..rounds {
        let s0 = Instant::now();
        a_tx.send(i + 1).await.unwrap();
        let v = b_rx.recv().await.unwrap();
        lat.push(s0.elapsed().as_nanos() as u64);
        acc = acc.wrapping_add(v);
    }
    worker.await.unwrap();
    let elapsed = t0.elapsed().as_nanos() as u64;
    let (p50, p99, p999) = quantiles(&mut lat);
    BenchResult { elapsed_ns: elapsed, ops: rounds, digest: acc, p50_ns: p50, p99_ns: p99, p999_ns: p999 }
}

async fn run_chan_spsc_stream_word_c1(rounds: u64) -> BenchResult {
    let total = rounds * 64;
    let (tx, mut rx) = mpsc::channel::<u64>(64);
    let mut acc = 0u64;
    let t0 = Instant::now();
    let prod = tokio::spawn(async move {
        for i in 0..total {
            tx.send(i + 1).await.unwrap();
        }
    });
    for _ in 0..total {
        acc = acc.wrapping_add(rx.recv().await.unwrap());
    }
    prod.await.unwrap();
    let elapsed = t0.elapsed().as_nanos() as u64;
    BenchResult { elapsed_ns: elapsed, ops: total, digest: acc, p50_ns: 0, p99_ns: 0, p999_ns: 0 }
}

async fn run_chan_mpsc_contended_word_c1(rounds: u64) -> BenchResult {
    let producers = 8u64;
    let per = rounds * 8;
    let total = producers * per;
    let (tx, mut rx) = mpsc::channel::<u64>(8);
    let mut jobs = Vec::with_capacity(producers as usize);
    let mut acc = 0u64;
    let t0 = Instant::now();
    for p in 0..producers {
        let ptx = tx.clone();
        let start = p * per;
        jobs.push(tokio::spawn(async move {
            for i in 0..per {
                ptx.send(start + i + 1).await.unwrap();
            }
        }));
    }
    drop(tx);
    for _ in 0..total {
        acc = acc.wrapping_add(rx.recv().await.unwrap());
    }
    for job in jobs {
        job.await.unwrap();
    }
    let elapsed = t0.elapsed().as_nanos() as u64;
    BenchResult { elapsed_ns: elapsed, ops: total, digest: acc, p50_ns: 0, p99_ns: 0, p999_ns: 0 }
}

async fn run_chan_oneshot_reqreply_c1(rounds: u64) -> BenchResult {
    let (req_tx, mut req_rx) = mpsc::channel::<(u64, oneshot::Sender<u64>)>(16);
    let mut lat = Vec::with_capacity(rounds as usize);
    let server = tokio::spawn(async move {
        for _ in 0..rounds {
            let (val, reply) = req_rx.recv().await.unwrap();
            reply.send(val * 3 + 1).unwrap();
        }
    });
    let mut acc = 0u64;
    let t0 = Instant::now();
    for i in 0..rounds {
        let s0 = Instant::now();
        let (rtx, rrx) = oneshot::channel::<u64>();
        req_tx.send((i + 1, rtx)).await.unwrap();
        let v = rrx.await.unwrap();
        lat.push(s0.elapsed().as_nanos() as u64);
        acc = acc.wrapping_add(v);
    }
    server.await.unwrap();
    let elapsed = t0.elapsed().as_nanos() as u64;
    let (p50, p99, p999) = quantiles(&mut lat);
    BenchResult { elapsed_ns: elapsed, ops: rounds, digest: acc, p50_ns: p50, p99_ns: p99, p999_ns: p999 }
}

async fn run_chan_create_drop_c1(rounds: u64) -> BenchResult {
    let mut acc = 0u64;
    let t0 = Instant::now();
    for i in 0..rounds {
        let (tx, mut rx) = mpsc::channel::<u64>(16);
        tx.send(i + 1).await.unwrap();
        acc = acc.wrapping_add(rx.recv().await.unwrap());
        drop(tx);
        drop(rx);
    }
    let elapsed = t0.elapsed().as_nanos() as u64;
    BenchResult { elapsed_ns: elapsed, ops: rounds, digest: acc, p50_ns: 0, p99_ns: 0, p999_ns: 0 }
}

async fn run_chan_recv_timeout_ready_c1(rounds: u64) -> BenchResult {
    let (tx, mut rx) = mpsc::channel::<u64>(16);
    let mut acc = 0u64;
    let dur = Duration::from_secs(TIMEOUT_SECS);
    let t0 = Instant::now();
    for i in 0..rounds {
        tx.send(i + 1).await.unwrap();
        let v = tokio::time::timeout(dur, rx.recv()).await.unwrap().unwrap();
        acc = acc.wrapping_add(v);
    }
    let elapsed = t0.elapsed().as_nanos() as u64;
    BenchResult { elapsed_ns: elapsed, ops: rounds, digest: acc, p50_ns: 0, p99_ns: 0, p999_ns: 0 }
}

async fn run_timer_cancel_before_fire_c1(rounds: u64) -> BenchResult {
    let k = 64u64;
    let mut acc = 0u64;
    let t0 = Instant::now();
    for _ in 0..rounds {
        let (rtx, mut rrx) = mpsc::channel::<u64>(k as usize);
        let deadline = tokio::time::Instant::now() + Duration::from_secs(TIMEOUT_SECS);
        let mut jobs = Vec::with_capacity(k as usize);
        for i in 0..k {
            let tx = rtx.clone();
            let id = i + 1;
            jobs.push(tokio::spawn(async move {
                tx.send(id).await.unwrap();
                tokio::time::sleep_until(deadline).await;
                panic!("cancelled timer fired unexpectedly");
            }));
        }
        drop(rtx);
        for _ in 0..k {
            acc = acc.wrapping_add(rrx.recv().await.unwrap());
        }
        for job in &jobs {
            job.abort();
        }
        for job in jobs {
            match job.await {
                Err(e) if e.is_cancelled() => acc = acc.wrapping_add(1_000_003),
                _ => panic!("expected cancelled timer"),
            }
        }
    }
    let elapsed = t0.elapsed().as_nanos() as u64;
    BenchResult { elapsed_ns: elapsed, ops: rounds * k, digest: acc, p50_ns: 0, p99_ns: 0, p999_ns: 0 }
}

async fn run_cancel_tree_cascade_c1(rounds: u64) -> BenchResult {
    let mut acc = 0u64;
    let t0 = Instant::now();
    for _ in 0..rounds {
        let (rtx, mut rrx) = mpsc::channel::<u64>(16);
        let (cancel_tx, mut cancel_rx) = watch::channel(false);
        let root = tokio::spawn(async move {
            let mut mids = JoinSet::new();
            for m in 0..4u64 {
                let mtx = rtx.clone();
                let mut m_cancel = cancel_rx.clone();
                mids.spawn(async move {
                    let mut leaves = JoinSet::new();
                    for l in 0..4u64 {
                        let ltx = mtx.clone();
                        let id = m * 4 + l + 1;
                        leaves.spawn(async move {
                            let (_keep, mut empty_rx) = mpsc::channel::<u64>(1);
                            ltx.send(id).await.unwrap();
                            let _ = empty_rx.recv().await;
                            panic!("leaf woke without cancellation");
                        });
                    }
                    drop(mtx);
                    let _ = m_cancel.changed().await;
                    leaves.shutdown().await;
                });
            }
            drop(rtx);
            let _ = cancel_rx.changed().await;
            while let Some(res) = mids.join_next().await {
                res.unwrap();
            }
        });
        for _ in 0..16 {
            acc = acc.wrapping_add(rrx.recv().await.unwrap());
        }
        cancel_tx.send(true).unwrap();
        root.await.unwrap();
        acc = acc.wrapping_add(21 * 1_000_003);
    }
    let elapsed = t0.elapsed().as_nanos() as u64;
    BenchResult { elapsed_ns: elapsed, ops: rounds * 21, digest: acc, p50_ns: 0, p99_ns: 0, p999_ns: 0 }
}

async fn run_conn_mpsc_word_c4(rounds: u64) -> BenchResult {
    let producers = 4u64;
    let per = rounds * 16;
    let total = producers * per;
    let (tx, mut rx) = mpsc::channel::<u64>(64);
    let mut jobs = Vec::with_capacity(producers as usize);
    let mut acc = 0u64;
    let t0 = Instant::now();
    for p in 0..producers {
        let ptx = tx.clone();
        let start = p * per;
        jobs.push(tokio::spawn(async move {
            for i in 0..per {
                ptx.send(start + i + 1).await.unwrap();
            }
        }));
    }
    drop(tx);
    for _ in 0..total {
        acc = acc.wrapping_add(rx.recv().await.unwrap());
    }
    for job in jobs {
        job.await.unwrap();
    }
    let elapsed = t0.elapsed().as_nanos() as u64;
    BenchResult { elapsed_ns: elapsed, ops: total, digest: acc, p50_ns: 0, p99_ns: 0, p999_ns: 0 }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        process::exit(2);
    }
    if args[1] == "list" {
        for c in CASES {
            println!("{}\t{}\t{}\t{}", c.name, c.rounds, c.cores, c.has_latency);
        }
        return;
    }
    if args.len() < 3 {
        process::exit(2);
    }
    let rounds: u64 = args[1].parse().unwrap_or_else(|_| process::exit(2));
    if rounds == 0 {
        process::exit(2);
    }
    let name = args[2].as_str();
    let case = CASES.iter().find(|c| c.name == name).unwrap_or_else(|| process::exit(2));
    let cores = args.get(3).and_then(|s| s.parse::<usize>().ok()).unwrap_or(case.cores);
    let rt = make_rt(cores);
    let res = rt.block_on(async {
        match name {
            "chan_spsc_ready_word_c1" => run_chan_spsc_ready_word_c1(rounds).await,
            "chan_spsc_pingpong_word_c1" => run_chan_spsc_pingpong_word_c1(rounds).await,
            "chan_spsc_stream_word_c1" => run_chan_spsc_stream_word_c1(rounds).await,
            "chan_mpsc_contended_word_c1" => run_chan_mpsc_contended_word_c1(rounds).await,
            "chan_oneshot_reqreply_c1" => run_chan_oneshot_reqreply_c1(rounds).await,
            "chan_create_drop_c1" => run_chan_create_drop_c1(rounds).await,
            "chan_recv_timeout_ready_c1" => run_chan_recv_timeout_ready_c1(rounds).await,
            "timer_cancel_before_fire_c1" => run_timer_cancel_before_fire_c1(rounds).await,
            "cancel_tree_cascade_c1" => run_cancel_tree_cascade_c1(rounds).await,
            "conn_mpsc_word_c4" => run_conn_mpsc_word_c4(rounds).await,
            _ => process::exit(2),
        }
    });
    println!(
        "{}\t{}\t{}\t{:016x}\t{}\t{}\t{}",
        name, res.elapsed_ns, res.ops, res.digest, res.p50_ns, res.p99_ns, res.p999_ns
    );
}
