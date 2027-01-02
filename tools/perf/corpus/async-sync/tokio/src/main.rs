use std::env;
use std::process;
use std::sync::Arc;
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
    Case { name: "chan_spsc_batch_word_c1", rounds: 4000, cores: 1, has_latency: 0 },
    Case { name: "chan_try_relay_word_c1", rounds: 2000, cores: 1, has_latency: 0 },
    Case { name: "chan_spsc_64b_owned_c1", rounds: 1000, cores: 1, has_latency: 0 },
    Case { name: "chan_spsc_4k_owned_c1", rounds: 400, cores: 1, has_latency: 0 },
    Case { name: "chan_spsc_4k_arc_c1", rounds: 2000, cores: 1, has_latency: 0 },
    Case { name: "chan_close_drain_c1", rounds: 4000, cores: 1, has_latency: 0 },
    Case { name: "chan_try_poll_full_empty_c1", rounds: 100000, cores: 1, has_latency: 0 },
    Case { name: "chan_pipeline_depth8_c1", rounds: 10000, cores: 1, has_latency: 0 },
    Case { name: "conn_spsc_pingpong_word_c2", rounds: 10000, cores: 2, has_latency: 1 },
    Case { name: "conn_spsc_64b_owned_c2", rounds: 500, cores: 2, has_latency: 0 },
    Case { name: "conn_spsc_4k_owned_c2", rounds: 200, cores: 2, has_latency: 0 },
    Case { name: "conn_spsc_4k_shared_c2", rounds: 2000, cores: 2, has_latency: 0 },
    Case { name: "conn_mpsc_word_c2", rounds: 2000, cores: 2, has_latency: 0 },
    Case { name: "conn_mpsc_word_c8", rounds: 2000, cores: 8, has_latency: 0 },
    Case { name: "conn_oneshot_reqreply_c4", rounds: 8000, cores: 4, has_latency: 1 },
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
        Builder::new_current_thread().enable_time().build().unwrap()
    } else {
        Builder::new_multi_thread().worker_threads(cores).enable_time().build().unwrap()
    }
}

fn make_buf(len: usize, seq: u64) -> Vec<u8> {
    let mut b = vec![0u8; len];
    b[0] = (seq & 0xff) as u8;
    b[len - 1] = ((seq >> 8) & 0xff) as u8;
    b
}

fn check_buf(b: &[u8], len: usize) -> u64 {
    (b[0] as u64) + ((b[len - 1] as u64) << 8) + (b.len() as u64)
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

async fn run_chan_spsc_pingpong_word(rounds: u64) -> BenchResult {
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

async fn run_conn_mpsc_word_n(rounds: u64, producers: u64) -> BenchResult {
    let per = rounds * 64 / producers;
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

async fn run_chan_spsc_batch_word_c1(rounds: u64) -> BenchResult {
    let (tx, mut rx) = mpsc::channel::<u64>(64);
    let mut recv_buf = Vec::with_capacity(64);
    let mut acc = 0u64;
    let t0 = Instant::now();
    for r in 0..rounds {
        let base = r * 64;
        for i in 0..64 {
            tx.try_send(base + i + 1).unwrap();
        }
        recv_buf.clear();
        let got = rx.recv_many(&mut recv_buf, 64).await;
        assert_eq!(got, 64);
        for v in &recv_buf {
            acc = acc.wrapping_add(*v);
        }
    }
    let elapsed = t0.elapsed().as_nanos() as u64;
    BenchResult { elapsed_ns: elapsed, ops: rounds * 64, digest: acc, p50_ns: 0, p99_ns: 0, p999_ns: 0 }
}

async fn run_chan_try_relay_word_c1(rounds: u64) -> BenchResult {
    let (tx1, mut rx1) = mpsc::channel::<u64>(64);
    let (tx2, mut rx2) = mpsc::channel::<u64>(64);
    let mut tmp = Vec::with_capacity(64);
    let mut acc = 0u64;
    let t0 = Instant::now();
    for r in 0..rounds {
        let base = r * 64;
        for i in 0..64 {
            tx1.send(base + i + 1).await.unwrap();
        }
        tmp.clear();
        let moved = rx1.recv_many(&mut tmp, 64).await;
        assert_eq!(moved, 64);
        for v in tmp.drain(..) {
            tx2.try_send(v).unwrap();
        }
        for _ in 0..64 {
            acc = acc.wrapping_add(rx2.recv().await.unwrap());
        }
    }
    let elapsed = t0.elapsed().as_nanos() as u64;
    BenchResult { elapsed_ns: elapsed, ops: rounds * 64, digest: acc, p50_ns: 0, p99_ns: 0, p999_ns: 0 }
}

async fn run_chan_spsc_bytes_owned(rounds: u64, per_round: u64, cap: usize, len: usize) -> BenchResult {
    let total = rounds * per_round;
    let (tx, mut rx) = mpsc::channel::<Vec<u8>>(cap);
    let mut acc = 0u64;
    let t0 = Instant::now();
    let prod = tokio::spawn(async move {
        for i in 0..total {
            tx.send(make_buf(len, i + 1)).await.unwrap();
        }
    });
    for _ in 0..total {
        let b = rx.recv().await.unwrap();
        acc = acc.wrapping_add(check_buf(&b, len));
    }
    prod.await.unwrap();
    let elapsed = t0.elapsed().as_nanos() as u64;
    BenchResult { elapsed_ns: elapsed, ops: total, digest: acc, p50_ns: 0, p99_ns: 0, p999_ns: 0 }
}

async fn run_chan_spsc_4k_shared(rounds: u64) -> BenchResult {
    let total = rounds * 64;
    let mut raw = Vec::with_capacity(4096);
    for i in 0..4096u64 {
        raw.push(((i * 13 + 7) % 251) as u8);
    }
    let payload = Arc::new(raw);
    let (tx, mut rx) = mpsc::channel::<Arc<Vec<u8>>>(64);
    let mut acc = 0u64;
    let t0 = Instant::now();
    let prod = tokio::spawn(async move {
        for _ in 0..total {
            tx.send(Arc::clone(&payload)).await.unwrap();
        }
    });
    for i in 0..total {
        let b = rx.recv().await.unwrap();
        acc = acc.wrapping_add((b[(i & 4095) as usize] as u64) + (b.len() as u64));
    }
    prod.await.unwrap();
    let elapsed = t0.elapsed().as_nanos() as u64;
    BenchResult { elapsed_ns: elapsed, ops: total, digest: acc, p50_ns: 0, p99_ns: 0, p999_ns: 0 }
}

async fn run_chan_close_drain_c1(rounds: u64) -> BenchResult {
    let mut acc = 0u64;
    let t0 = Instant::now();
    for r in 0..rounds {
        let (tx, mut rx) = mpsc::channel::<u64>(32);
        let base = r * 32;
        for i in 0..32 {
            tx.send(base + i + 1).await.unwrap();
        }
        drop(tx);
        while let Some(v) = rx.recv().await {
            acc = acc.wrapping_add(v);
        }
        acc = acc.wrapping_add(1_000_003);
        match rx.try_recv() {
            Err(mpsc::error::TryRecvError::Disconnected) => acc = acc.wrapping_add(7),
            _ => panic!("expected closed channel"),
        }
    }
    let elapsed = t0.elapsed().as_nanos() as u64;
    BenchResult { elapsed_ns: elapsed, ops: rounds * 32, digest: acc, p50_ns: 0, p99_ns: 0, p999_ns: 0 }
}

async fn run_chan_try_poll_full_empty_c1(rounds: u64) -> BenchResult {
    let (tx, mut rx) = mpsc::channel::<u64>(1);
    let mut acc = 0u64;
    let t0 = Instant::now();
    for i in 0..rounds {
        match rx.try_recv() {
            Err(mpsc::error::TryRecvError::Empty) => acc = acc.wrapping_add(1),
            _ => panic!("expected empty"),
        }
        tx.try_send(i + 1).unwrap();
        match tx.try_send(i + 2) {
            Err(mpsc::error::TrySendError::Full(v)) => acc = acc.wrapping_add(v),
            _ => panic!("expected full"),
        }
        let v = rx.try_recv().unwrap();
        acc = acc.wrapping_add(v);
    }
    let elapsed = t0.elapsed().as_nanos() as u64;
    BenchResult { elapsed_ns: elapsed, ops: rounds * 4, digest: acc, p50_ns: 0, p99_ns: 0, p999_ns: 0 }
}

async fn run_chan_pipeline_depth8_c1(rounds: u64) -> BenchResult {
    let stages = 8u64;
    let (head_tx, mut cur_rx) = mpsc::channel::<u64>(16);
    let mut jobs = Vec::with_capacity(stages as usize);
    for s in 0..stages {
        let (next_tx, next_rx) = mpsc::channel::<u64>(16);
        let add = s + 1;
        jobs.push(tokio::spawn(async move {
            for _ in 0..rounds {
                let v = cur_rx.recv().await.unwrap();
                next_tx.send(v + add).await.unwrap();
            }
        }));
        cur_rx = next_rx;
    }
    let mut tail_rx = cur_rx;
    let mut acc = 0u64;
    let t0 = Instant::now();
    let prod = tokio::spawn(async move {
        for i in 0..rounds {
            head_tx.send(i + 1).await.unwrap();
        }
    });
    for _ in 0..rounds {
        acc = acc.wrapping_add(tail_rx.recv().await.unwrap());
    }
    prod.await.unwrap();
    for job in jobs {
        job.await.unwrap();
    }
    let elapsed = t0.elapsed().as_nanos() as u64;
    BenchResult { elapsed_ns: elapsed, ops: rounds * stages, digest: acc, p50_ns: 0, p99_ns: 0, p999_ns: 0 }
}

async fn run_conn_oneshot_reqreply_c4(rounds: u64) -> BenchResult {
    let clients = 4u64;
    let per = rounds / clients;
    let total = clients * per;
    let (req_tx, mut req_rx) = mpsc::channel::<(u64, oneshot::Sender<u64>)>(32);
    let server = tokio::spawn(async move {
        for _ in 0..total {
            let (val, reply) = req_rx.recv().await.unwrap();
            reply.send(val * 3 + 1).unwrap();
        }
    });
    let mut jobs = Vec::with_capacity(clients as usize);
    let mut all_lat = Vec::with_capacity(total as usize);
    let mut acc = 0u64;
    let t0 = Instant::now();
    for p in 0..clients {
        let tx = req_tx.clone();
        let start = p * per;
        jobs.push(tokio::spawn(async move {
            let mut lat = Vec::with_capacity(per as usize);
            let mut sum = 0u64;
            for i in 0..per {
                let s0 = Instant::now();
                let (rtx, rrx) = oneshot::channel::<u64>();
                tx.send((start + i + 1, rtx)).await.unwrap();
                let v = rrx.await.unwrap();
                lat.push(s0.elapsed().as_nanos() as u64);
                sum = sum.wrapping_add(v);
            }
            (sum, lat)
        }));
    }
    drop(req_tx);
    for job in jobs {
        let (sum, lat) = job.await.unwrap();
        acc = acc.wrapping_add(sum);
        all_lat.extend(lat);
    }
    server.await.unwrap();
    let elapsed = t0.elapsed().as_nanos() as u64;
    let (p50, p99, p999) = quantiles(&mut all_lat);
    BenchResult { elapsed_ns: elapsed, ops: total, digest: acc, p50_ns: p50, p99_ns: p99, p999_ns: p999 }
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
            "chan_spsc_pingpong_word_c1" => run_chan_spsc_pingpong_word(rounds).await,
            "chan_spsc_stream_word_c1" => run_chan_spsc_stream_word_c1(rounds).await,
            "chan_mpsc_contended_word_c1" => run_chan_mpsc_contended_word_c1(rounds).await,
            "chan_oneshot_reqreply_c1" => run_chan_oneshot_reqreply_c1(rounds).await,
            "chan_create_drop_c1" => run_chan_create_drop_c1(rounds).await,
            "chan_recv_timeout_ready_c1" => run_chan_recv_timeout_ready_c1(rounds).await,
            "timer_cancel_before_fire_c1" => run_timer_cancel_before_fire_c1(rounds).await,
            "cancel_tree_cascade_c1" => run_cancel_tree_cascade_c1(rounds).await,
            "conn_mpsc_word_c4" => run_conn_mpsc_word_n(rounds, 4).await,
            "chan_spsc_batch_word_c1" => run_chan_spsc_batch_word_c1(rounds).await,
            "chan_try_relay_word_c1" => run_chan_try_relay_word_c1(rounds).await,
            "chan_spsc_64b_owned_c1" => run_chan_spsc_bytes_owned(rounds, 64, 32, 64).await,
            "chan_spsc_4k_owned_c1" => run_chan_spsc_bytes_owned(rounds, 32, 16, 4096).await,
            "chan_spsc_4k_arc_c1" => run_chan_spsc_4k_shared(rounds).await,
            "chan_close_drain_c1" => run_chan_close_drain_c1(rounds).await,
            "chan_try_poll_full_empty_c1" => run_chan_try_poll_full_empty_c1(rounds).await,
            "chan_pipeline_depth8_c1" => run_chan_pipeline_depth8_c1(rounds).await,
            "conn_spsc_pingpong_word_c2" => run_chan_spsc_pingpong_word(rounds).await,
            "conn_spsc_64b_owned_c2" => run_chan_spsc_bytes_owned(rounds, 64, 32, 64).await,
            "conn_spsc_4k_owned_c2" => run_chan_spsc_bytes_owned(rounds, 32, 16, 4096).await,
            "conn_spsc_4k_shared_c2" => run_chan_spsc_4k_shared(rounds).await,
            "conn_mpsc_word_c2" => run_conn_mpsc_word_n(rounds, 4).await,
            "conn_mpsc_word_c8" => run_conn_mpsc_word_n(rounds, 8).await,
            "conn_oneshot_reqreply_c4" => run_conn_oneshot_reqreply_c4(rounds).await,
            _ => process::exit(2),
        }
    });
    println!(
        "{}\t{}\t{}\t{:016x}\t{}\t{}\t{}",
        name, res.elapsed_ns, res.ops, res.digest, res.p50_ns, res.p99_ns, res.p999_ns
    );
}
