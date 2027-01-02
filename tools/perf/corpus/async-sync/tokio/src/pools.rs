use super::{BenchResult, Instant};
use tokio::sync::{mpsc, Mutex, Semaphore};

fn finish(elapsed_ns: u64, ops: u64, digest: u64) -> BenchResult {
    BenchResult {
        elapsed_ns,
        ops,
        digest,
        p50_ns: 0,
        p99_ns: 0,
        p999_ns: 0,
    }
}

pub(super) async fn semaphore(n: u64) -> BenchResult {
    let p = Semaphore::new(4);
    let start = Instant::now();
    for _ in 0..n {
        drop(p.acquire().await.unwrap());
    }
    let elapsed = start.elapsed().as_nanos() as u64;
    assert_eq!(p.available_permits(), 4);
    finish(elapsed, n, n)
}

pub(super) async fn mutex(n: u64) -> BenchResult {
    let p = Mutex::new(0u64);
    let start = Instant::now();
    for _ in 0..n {
        *p.lock().await += 1;
    }
    finish(start.elapsed().as_nanos() as u64, n, p.into_inner())
}

pub(super) async fn resource(n: u64) -> BenchResult {
    let (tx, mut rx) = mpsc::channel(8);
    for i in 0u64..8 {
        tx.try_send(i).unwrap();
    }
    let mut digest = 0u64;
    let start = Instant::now();
    for _ in 0..n {
        let x = rx.recv().await.unwrap() + 1;
        digest = digest.wrapping_add(x);
        tx.try_send(x).unwrap();
    }
    finish(start.elapsed().as_nanos() as u64, n, digest)
}

pub(super) async fn work_queue(n: u64) -> BenchResult {
    let (tx, mut rx) = mpsc::channel(8);
    let mut digest = 0u64;
    let start = Instant::now();
    for i in 0..n {
        tx.try_send(i).unwrap();
        digest = digest.wrapping_add(rx.recv().await.unwrap());
    }
    finish(start.elapsed().as_nanos() as u64, n, digest)
}

pub(super) async fn wait_group(n: u64) -> BenchResult {
    let p = Semaphore::new(1);
    let start = Instant::now();
    for _ in 0..n {
        drop(p.acquire().await.unwrap());
        if p.available_permits() != 1 {
            drop(p.acquire().await.unwrap());
        }
    }
    finish(start.elapsed().as_nanos() as u64, n, n)
}
