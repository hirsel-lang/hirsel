mod pools;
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

async fn selected(ch: &mut [(mpsc::Sender<u64>, mpsc::Receiver<u64>); 4], next: &mut usize) -> u64 {
    use std::task::Poll;
    std::future::poll_fn(|cx| {
        for offset in 0..4 {
            let i = (*next + offset) % 4;
            if let Poll::Ready(value) = ch[i].1.poll_recv(cx) {
                *next = (i + 1) % 4;
                return Poll::Ready((i as u64 + 1) * 1000003 + value.unwrap());
            }
        }
        Poll::Pending
    }).await
}

async fn select_four(rounds: u64, producers: bool) -> BenchResult {
    let mut ch = std::array::from_fn(|_| mpsc::channel::<u64>(8));
    let mut next = 0;
    let mut digest = 0u64;
    let start = Instant::now();
    if producers {
        let jobs = std::array::from_fn::<_, 4, _>(|i| {
            let tx = ch[i].0.clone();
            tokio::spawn(async move {
                for j in 0..rounds {
                    tx.send(j + 1).await.unwrap();
                }
            })
        });
        for _ in 0..rounds * 4 {
            digest = digest.wrapping_add(selected(&mut ch, &mut next).await);
        }
        for job in jobs {
            job.await.unwrap();
        }
    } else {
        for i in 0..rounds {
            for (tx, _) in &ch {
                tx.send(i + 1).await.unwrap();
            }
            for _ in 0..4 {
                digest = digest.wrapping_add(selected(&mut ch, &mut next).await);
            }
        }
    }
    let elapsed = start.elapsed().as_nanos() as u64;
    BenchResult { elapsed_ns: elapsed, ops: rounds * 4, digest, p50_ns: 0, p99_ns: 0, p999_ns: 0 }
}

async fn run_select_ready_4src_c1(rounds: u64) -> BenchResult {
    select_four(rounds, false).await
}

async fn run_select_prodcons_4src_c1(rounds: u64) -> BenchResult {
    select_four(rounds, true).await
}

const CASES: &[Case] = &[
    Case { name: "pool_semaphore_ready_c1", rounds: 500000, cores: 1, has_latency: 0 },
    Case { name: "pool_mutex_ready_c1", rounds: 500000, cores: 1, has_latency: 0 },
    Case { name: "pool_resource_ready_c1", rounds: 500000, cores: 1, has_latency: 0 },
    Case { name: "pool_work_queue_ready_c1", rounds: 500000, cores: 1, has_latency: 0 },
    Case { name: "pool_wait_group_ready_c1", rounds: 500000, cores: 1, has_latency: 0 },
    Case { name: "chan_spsc_ready_word_c1", rounds: 2000, cores: 1, has_latency: 0 },
    Case { name: "chan_spsc_pingpong_word_c1", rounds: 20000, cores: 1, has_latency: 1 },
    Case { name: "chan_spsc_stream_word_c1", rounds: 4000, cores: 1, has_latency: 0 },
    Case { name: "chan_mpsc_contended_word_c1", rounds: 2000, cores: 1, has_latency: 0 },
    Case { name: "chan_oneshot_reqreply_c1", rounds: 20000, cores: 1, has_latency: 1 },
    Case { name: "select_ready_4src_c1", rounds: 50000, cores: 1, has_latency: 0 },
    Case { name: "select_prodcons_4src_c1", rounds: 50000, cores: 1, has_latency: 0 },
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
    Case { name: "latest_read_uncontended_c1", rounds: 5000, cores: 1, has_latency: 0 },
    Case { name: "latest_publish_read_c1", rounds: 100000, cores: 1, has_latency: 0 },
    Case { name: "posted_read_contended_c4", rounds: 20000, cores: 4, has_latency: 0 },
    Case { name: "posted_read_contended_c8", rounds: 10000, cores: 8, has_latency: 0 },
    Case { name: "race_first_winner_c1", rounds: 1500, cores: 1, has_latency: 0 },
    Case { name: "waitgroup_fanout_join_c1", rounds: 500, cores: 1, has_latency: 0 },
    Case { name: "waitgroup_fanout_join_c4", rounds: 400, cores: 4, has_latency: 0 },
    Case { name: "inbox_multiplex_4src_c1", rounds: 20000, cores: 1, has_latency: 0 },
    Case { name: "chan_recv_timeout_wait_c1", rounds: 15000, cores: 1, has_latency: 1 },
    Case { name: "timer_sleep_short_c1", rounds: 40, cores: 1, has_latency: 1 },
    Case { name: "timer_interval_tick_c1", rounds: 150, cores: 1, has_latency: 1 },
    Case { name: "timer_recv_timeout_expire_c1", rounds: 80, cores: 1, has_latency: 1 },
    Case { name: "timer_many_armed_c4", rounds: 50, cores: 4, has_latency: 0 },
    Case { name: "timer_clock_now_c1", rounds: 10000, cores: 1, has_latency: 0 },
    Case { name: "cancel_tree_cascade_c4", rounds: 100, cores: 4, has_latency: 0 },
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

async fn run_latest_read_uncontended_c1(rounds: u64) -> BenchResult {
    let (_tx, rx) = watch::channel(42u64);
    let mut acc = 0u64;
    let t0 = Instant::now();
    for _ in 0..rounds {
        for i in 0..64u64 {
            let v = *rx.borrow();
            acc = acc.wrapping_add(v + i);
        }
    }
    let elapsed = t0.elapsed().as_nanos() as u64;
    BenchResult { elapsed_ns: elapsed, ops: rounds * 64, digest: acc, p50_ns: 0, p99_ns: 0, p999_ns: 0 }
}

async fn run_latest_publish_read_c1(rounds: u64) -> BenchResult {
    let (tx, rx) = watch::channel(0u64);
    let mut acc = 0u64;
    let t0 = Instant::now();
    for i in 0..rounds {
        tx.send_replace(i + 1);
        let v = *rx.borrow();
        acc = acc.wrapping_add(v);
    }
    let elapsed = t0.elapsed().as_nanos() as u64;
    BenchResult { elapsed_ns: elapsed, ops: rounds, digest: acc, p50_ns: 0, p99_ns: 0, p999_ns: 0 }
}

async fn run_posted_read_contended_n(rounds: u64, readers: u64) -> BenchResult {
    let reads_per = rounds * 2;
    let (tx, rx0) = watch::channel(0u64);
    let t0 = Instant::now();
    let pub_job = tokio::spawn(async move {
        for i in 0..rounds {
            tx.send_replace(i + 1);
        }
        rounds
    });
    let mut jobs = Vec::with_capacity(readers as usize);
    for _ in 0..readers {
        let rx = rx0.clone();
        jobs.push(tokio::spawn(async move {
            let mut prev = 0u64;
            let mut ok = 0u64;
            for _ in 0..reads_per {
                let v = *rx.borrow();
                if v < prev || v > rounds {
                    panic!("non-monotonic posted read");
                }
                prev = v;
                ok += 1;
            }
            ok
        }));
    }
    let p_last = pub_job.await.unwrap();
    let mut r_sum = 0u64;
    for job in jobs {
        r_sum = r_sum.wrapping_add(job.await.unwrap());
    }
    let fv = *rx0.borrow();
    assert_eq!(fv, rounds);
    let elapsed = t0.elapsed().as_nanos() as u64;
    let digest = p_last.wrapping_mul(1_000_003).wrapping_add(r_sum.wrapping_add(fv));
    BenchResult {
        elapsed_ns: elapsed,
        ops: rounds + readers * reads_per,
        digest,
        p50_ns: 0,
        p99_ns: 0,
        p999_ns: 0,
    }
}

async fn run_race_first_winner_c1(rounds: u64) -> BenchResult {
    let branches = 8u64;
    let mut acc = 0u64;
    let t0 = Instant::now();
    for r in 0..rounds {
        let winner = r % branches;
        let deadline = tokio::time::Instant::now() + Duration::from_secs(TIMEOUT_SECS);
        let mut set = JoinSet::new();
        for i in 0..branches {
            if i == winner {
                let val = (winner + 1) * (r + 1);
                set.spawn(async move { val });
            } else {
                set.spawn(async move {
                    tokio::time::sleep_until(deadline).await;
                    panic!("race loser fired unexpectedly");
                });
            }
        }
        let val = set.join_next().await.unwrap().unwrap();
        acc = acc.wrapping_add(val);
        set.abort_all();
        for _ in 1..branches {
            match set.join_next().await {
                Some(Err(e)) if e.is_cancelled() => acc = acc.wrapping_add(1_000_003),
                _ => panic!("expected cancelled race loser"),
            }
        }
    }
    let elapsed = t0.elapsed().as_nanos() as u64;
    BenchResult { elapsed_ns: elapsed, ops: rounds * branches, digest: acc, p50_ns: 0, p99_ns: 0, p999_ns: 0 }
}

async fn run_waitgroup_fanout_join_c1(rounds: u64) -> BenchResult {
    let width = 32u64;
    let mut acc = 0u64;
    let t0 = Instant::now();
    for r in 0..rounds {
        let mut set = JoinSet::new();
        let base = r * width;
        for i in 0..width {
            let v = base + i + 1;
            set.spawn(async move { v * 7 });
        }
        while let Some(res) = set.join_next().await {
            acc = acc.wrapping_add(res.unwrap());
        }
    }
    let elapsed = t0.elapsed().as_nanos() as u64;
    BenchResult { elapsed_ns: elapsed, ops: rounds * width, digest: acc, p50_ns: 0, p99_ns: 0, p999_ns: 0 }
}

async fn run_waitgroup_fanout_join_c4(rounds: u64) -> BenchResult {
    let width = 8u64;
    let mut acc = 0u64;
    let t0 = Instant::now();
    for r in 0..rounds {
        let mut set = JoinSet::new();
        let base = r * width;
        for i in 0..width {
            let seed = base + i + 1;
            set.spawn(async move {
                let mut sum = 0u64;
                for k in 0..64u64 {
                    sum = sum.wrapping_add(seed + k);
                }
                sum
            });
        }
        while let Some(res) = set.join_next().await {
            acc = acc.wrapping_add(res.unwrap());
        }
    }
    let elapsed = t0.elapsed().as_nanos() as u64;
    BenchResult { elapsed_ns: elapsed, ops: rounds * width, digest: acc, p50_ns: 0, p99_ns: 0, p999_ns: 0 }
}

async fn run_inbox_multiplex_4src_c1(rounds: u64) -> BenchResult {
    let srcs = 4u64;
    let total = rounds * srcs;
    let (tx, mut rx) = mpsc::channel::<(u64, u64)>(32);
    let mut jobs = Vec::with_capacity(srcs as usize);
    let t0 = Instant::now();
    for s in 0..srcs {
        let ptx = tx.clone();
        let src = s + 1;
        jobs.push(tokio::spawn(async move {
            for i in 0..rounds {
                ptx.send((src, i + 1)).await.unwrap();
            }
        }));
    }
    drop(tx);
    let mut acc = 0u64;
    for _ in 0..total {
        let (src, val) = rx.recv().await.unwrap();
        acc = acc.wrapping_add(src.wrapping_mul(1_000_003).wrapping_add(val));
    }
    for job in jobs {
        job.await.unwrap();
    }
    let elapsed = t0.elapsed().as_nanos() as u64;
    BenchResult { elapsed_ns: elapsed, ops: total, digest: acc, p50_ns: 0, p99_ns: 0, p999_ns: 0 }
}

async fn run_chan_recv_timeout_wait_c1(rounds: u64) -> BenchResult {
    let (a2b_tx, mut a2b_rx) = mpsc::channel::<u64>(1);
    let (b2a_tx, mut b2a_rx) = mpsc::channel::<u64>(1);
    let mut lat = Vec::with_capacity(rounds as usize);
    let peer = tokio::spawn(async move {
        for _ in 0..rounds {
            let v = a2b_rx.recv().await.unwrap();
            b2a_tx.send(v + 1).await.unwrap();
        }
    });
    let mut acc = 0u64;
    let t0 = Instant::now();
    for i in 0..rounds {
        let s0 = Instant::now();
        a2b_tx.send(i + 1).await.unwrap();
        let v = tokio::time::timeout(Duration::from_secs(TIMEOUT_SECS), b2a_rx.recv())
            .await
            .unwrap()
            .unwrap();
        lat.push(s0.elapsed().as_nanos() as u64);
        acc = acc.wrapping_add(v);
    }
    peer.await.unwrap();
    let elapsed = t0.elapsed().as_nanos() as u64;
    let (p50, p99, p999) = quantiles(&mut lat);
    BenchResult { elapsed_ns: elapsed, ops: rounds, digest: acc, p50_ns: p50, p99_ns: p99, p999_ns: p999 }
}

async fn run_timer_sleep_short_c1(rounds: u64) -> BenchResult {
    let width = 32u64;
    let mut lat = Vec::with_capacity((rounds * width) as usize);
    let mut acc = 0u64;
    let t0 = Instant::now();
    for r in 0..rounds {
        let deadline = tokio::time::Instant::now() + Duration::from_micros(200);
        let mut set = JoinSet::new();
        let base = r * width;
        for i in 0..width {
            let val = base + i + 1;
            set.spawn(async move {
                tokio::time::sleep_until(deadline).await;
                let now = tokio::time::Instant::now();
                let late = now.saturating_duration_since(deadline).as_nanos() as u64;
                (val, late)
            });
        }
        while let Some(res) = set.join_next().await {
            let (val, late) = res.unwrap();
            acc = acc.wrapping_add(val);
            lat.push(late);
        }
    }
    let elapsed = t0.elapsed().as_nanos() as u64;
    let (p50, p99, p999) = quantiles(&mut lat);
    BenchResult { elapsed_ns: elapsed, ops: rounds * width, digest: acc, p50_ns: p50, p99_ns: p99, p999_ns: p999 }
}

async fn run_timer_interval_tick_c1(rounds: u64) -> BenchResult {
    let period = Duration::from_micros(100);
    let mut lat = Vec::with_capacity(rounds as usize);
    let mut acc = 0u64;
    let start = tokio::time::Instant::now();
    let mut iv = tokio::time::interval_at(start + period, period);
    for i in 0..rounds {
        let target = start + Duration::from_micros((i + 1) * 100);
        iv.tick().await;
        let now = tokio::time::Instant::now();
        lat.push(now.saturating_duration_since(target).as_nanos() as u64);
        acc = acc.wrapping_add(i + 1);
    }
    let elapsed = start.elapsed().as_nanos() as u64;
    let (p50, p99, p999) = quantiles(&mut lat);
    BenchResult { elapsed_ns: elapsed, ops: rounds, digest: acc, p50_ns: p50, p99_ns: p99, p999_ns: p999 }
}

async fn run_timer_recv_timeout_expire_c1(rounds: u64) -> BenchResult {
    let width = 16u64;
    let mut lat = Vec::with_capacity((rounds * width) as usize);
    let mut acc = 0u64;
    let t0 = Instant::now();
    for r in 0..rounds {
        let deadline = tokio::time::Instant::now() + Duration::from_micros(100);
        let mut set = JoinSet::new();
        let base = r * width;
        for i in 0..width {
            let val = base + i + 1;
            set.spawn(async move {
                let (_keep, mut rx) = mpsc::channel::<u64>(1);
                match tokio::time::timeout_at(deadline, rx.recv()).await {
                    Err(_) => {
                        let now = tokio::time::Instant::now();
                        let late = now.saturating_duration_since(deadline).as_nanos() as u64;
                        (val, late)
                    }
                    Ok(_) => panic!("expected receive timeout"),
                }
            });
        }
        while let Some(res) = set.join_next().await {
            let (val, late) = res.unwrap();
            acc = acc.wrapping_add(val);
            lat.push(late);
        }
    }
    let elapsed = t0.elapsed().as_nanos() as u64;
    let (p50, p99, p999) = quantiles(&mut lat);
    BenchResult { elapsed_ns: elapsed, ops: rounds * width, digest: acc, p50_ns: p50, p99_ns: p99, p999_ns: p999 }
}

async fn run_timer_many_armed_c4(rounds: u64) -> BenchResult {
    let units = 4u64;
    let k = 64u64;
    let mut jobs = Vec::with_capacity(units as usize);
    let t0 = Instant::now();
    for _ in 0..units {
        jobs.push(tokio::spawn(async move {
            let mut acc = 0u64;
            for _ in 0..rounds {
                let (rtx, mut rrx) = mpsc::channel::<u64>(k as usize);
                let deadline = tokio::time::Instant::now() + Duration::from_secs(TIMEOUT_SECS);
                let mut inner = Vec::with_capacity(k as usize);
                for i in 0..k {
                    let tx = rtx.clone();
                    let id = i + 1;
                    inner.push(tokio::spawn(async move {
                        tx.send(id).await.unwrap();
                        tokio::time::sleep_until(deadline).await;
                        panic!("cancelled timer fired unexpectedly");
                    }));
                }
                drop(rtx);
                for _ in 0..k {
                    acc = acc.wrapping_add(rrx.recv().await.unwrap());
                }
                for h in &inner {
                    h.abort();
                }
                for h in inner {
                    match h.await {
                        Err(e) if e.is_cancelled() => acc = acc.wrapping_add(1_000_003),
                        _ => panic!("expected cancelled timer"),
                    }
                }
            }
            acc
        }));
    }
    let mut acc = 0u64;
    for job in jobs {
        acc = acc.wrapping_add(job.await.unwrap());
    }
    let elapsed = t0.elapsed().as_nanos() as u64;
    BenchResult { elapsed_ns: elapsed, ops: rounds * units * k, digest: acc, p50_ns: 0, p99_ns: 0, p999_ns: 0 }
}

async fn run_timer_clock_now_c1(rounds: u64) -> BenchResult {
    let total = rounds * 64;
    let mut prev = Instant::now();
    let t0 = prev;
    let mut acc = 0u64;
    for _ in 0..total {
        let now = Instant::now();
        if now < prev {
            panic!("monotonic clock regressed");
        }
        prev = now;
        acc = acc.wrapping_add(1);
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
            "pool_semaphore_ready_c1" => pools::semaphore(rounds).await,
            "pool_mutex_ready_c1" => pools::mutex(rounds).await,
            "pool_resource_ready_c1" => pools::resource(rounds).await,
            "pool_work_queue_ready_c1" => pools::work_queue(rounds).await,
            "pool_wait_group_ready_c1" => pools::wait_group(rounds).await,
            "chan_spsc_ready_word_c1" => run_chan_spsc_ready_word_c1(rounds).await,
            "chan_spsc_pingpong_word_c1" => run_chan_spsc_pingpong_word(rounds).await,
            "chan_spsc_stream_word_c1" => run_chan_spsc_stream_word_c1(rounds).await,
            "chan_mpsc_contended_word_c1" => run_chan_mpsc_contended_word_c1(rounds).await,
            "chan_oneshot_reqreply_c1" => run_chan_oneshot_reqreply_c1(rounds).await,
            "select_ready_4src_c1" => run_select_ready_4src_c1(rounds).await,
            "select_prodcons_4src_c1" => run_select_prodcons_4src_c1(rounds).await,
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
            "latest_read_uncontended_c1" => run_latest_read_uncontended_c1(rounds).await,
            "latest_publish_read_c1" => run_latest_publish_read_c1(rounds).await,
            "posted_read_contended_c4" => run_posted_read_contended_n(rounds, 3).await,
            "posted_read_contended_c8" => run_posted_read_contended_n(rounds, 7).await,
            "race_first_winner_c1" => run_race_first_winner_c1(rounds).await,
            "waitgroup_fanout_join_c1" => run_waitgroup_fanout_join_c1(rounds).await,
            "waitgroup_fanout_join_c4" => run_waitgroup_fanout_join_c4(rounds).await,
            "inbox_multiplex_4src_c1" => run_inbox_multiplex_4src_c1(rounds).await,
            "chan_recv_timeout_wait_c1" => run_chan_recv_timeout_wait_c1(rounds).await,
            "timer_sleep_short_c1" => run_timer_sleep_short_c1(rounds).await,
            "timer_interval_tick_c1" => run_timer_interval_tick_c1(rounds).await,
            "timer_recv_timeout_expire_c1" => run_timer_recv_timeout_expire_c1(rounds).await,
            "timer_many_armed_c4" => run_timer_many_armed_c4(rounds).await,
            "timer_clock_now_c1" => run_timer_clock_now_c1(rounds).await,
            "cancel_tree_cascade_c4" => run_cancel_tree_cascade_c1(rounds).await,
            _ => process::exit(2),
        }
    });
    println!(
        "{}\t{}\t{}\t{:016x}\t{}\t{}\t{}",
        name, res.elapsed_ns, res.ops, res.digest, res.p50_ns, res.p99_ns, res.p999_ns
    );
}
