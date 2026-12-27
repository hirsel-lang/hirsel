use std::{
    env,
    fs::{File, OpenOptions},
    io::{Read, Write},
    time::{Duration, Instant},
};
use tokio::{
    sync::mpsc::{channel, Sender},
    time::sleep_until,
};

const CAP: usize = 4;
type Message = (u64, u64);
struct Run {
    latency: Vec<u64>,
    sum: u64,
    completed: u64,
    cancelled: u64,
    dropped: u64,
}
impl Run {
    fn new(samples: usize) -> Self {
        Self {
            latency: Vec::with_capacity(samples),
            sum: 0,
            completed: 0,
            cancelled: 0,
            dropped: 0,
        }
    }
    fn digest(&self) -> u64 {
        self.sum + 1_000_003 * (self.completed + self.cancelled) + 1_000_037 * self.dropped
    }
}
fn now(origin: Instant) -> u64 {
    origin.elapsed().as_nanos() as u64
}

async fn fanout(p: usize, n: usize) -> Run {
    let origin = Instant::now();
    let mut r = Run::new(p * n);
    let (tx, mut rx) = channel::<Message>(CAP);
    let (ready, mut started) = channel(p);
    let mut seen = vec![0; p];
    let mut jobs = Vec::with_capacity(p);
    for x in 0..p {
        let tx = tx.clone();
        let ready = ready.clone();
        jobs.push(tokio::spawn(async move {
            ready.send((x * n) as u64).await.unwrap();
            for seq in 1..=n {
                tx.send(((x * n + seq) as u64, now(origin))).await.unwrap();
            }
        }));
    }
    drop(tx);
    for _ in 0..p {
        started.recv().await.unwrap();
    }
    for _ in 0..p * n {
        let (id, sent) = rx.recv().await.unwrap();
        r.latency.push(now(origin) - sent);
        let x = (id as usize - 1) / n;
        seen[x] += 1;
        assert!(seen[x] <= n && x * n + seen[x] == id as usize);
        r.sum += id;
    }
    for job in jobs {
        job.await.unwrap();
        r.completed += 1;
    }
    r
}

async fn cancel(p: usize, n: usize) -> Run {
    let origin = Instant::now();
    let mut r = Run::new(CAP * p * n);
    for wave in 0..n {
        let (ready, mut started) = channel(3 * p);
        let mut jobs = Vec::with_capacity(3 * p);
        let mut queues = Vec::with_capacity(p);
        for x in 0..p {
            let (tx, rx) = channel::<Message>(CAP);
            queues.push(rx);
            let base = (wave * p + x) * (CAP + 1);
            let send_ready = ready.clone();
            jobs.push(tokio::spawn(async move {
                for seq in 1..=CAP {
                    tx.send(((base + seq) as u64, now(origin))).await.unwrap();
                }
                let pending = ((base + CAP + 1) as u64, now(origin));
                send_ready.send(pending.0).await.unwrap();
                tx.send(pending).await.unwrap();
                panic!("send completed on full queue");
            }));
            let recv_ready = ready.clone();
            jobs.push(tokio::spawn(async move {
                let (_keep, mut rx) = channel::<Message>(CAP);
                recv_ready.send(0).await.unwrap();
                rx.recv().await.unwrap();
                panic!("receive completed on empty queue");
            }));
            let timer_ready = ready.clone();
            jobs.push(tokio::spawn(async move {
                let timer = tokio::time::sleep(Duration::from_secs(60));
                timer_ready.send(0).await.unwrap();
                timer.await;
                panic!("long timer fired");
            }));
        }
        let mut offers = 0;
        for _ in 0..3 * p {
            if started.recv().await.unwrap() != 0 {
                offers += CAP + 1;
            }
        }
        for job in &jobs {
            job.abort();
        }
        for job in jobs.into_iter().rev() {
            assert!(job.await.unwrap_err().is_cancelled());
            r.cancelled += 1;
        }
        let before = r.latency.len();
        for (x, mut rx) in queues.into_iter().enumerate().rev() {
            let base = (wave * p + x) * (CAP + 1);
            for seq in 1..=CAP {
                let (id, sent) = rx.recv().await.unwrap();
                r.latency.push(now(origin) - sent);
                assert_eq!(id, (base + seq) as u64);
                r.sum += id;
            }
            assert!(rx.recv().await.is_none());
        }
        r.dropped += (offers - (r.latency.len() - before)) as u64;
    }
    r
}

async fn timer_producer(base: usize, announce: Sender<Sender<Instant>>) -> Run {
    let count = 8;
    let mut r = Run::new(4);
    let (ready, mut started) = channel(count);
    let mut jobs = Vec::with_capacity(count);
    let (gate, mut start) = channel(1);
    announce.send(gate).await.unwrap();
    let deadline = start.recv().await.unwrap();
    for i in 0..count {
        let ready = ready.clone();
        let id = base + i + 1;
        jobs.push(tokio::spawn(async move {
            let timer = sleep_until(deadline.into());
            ready.send(0u64).await.unwrap();
            timer.await;
            (
                id,
                Instant::now()
                    .checked_duration_since(deadline)
                    .unwrap()
                    .as_nanos() as u64,
            )
        }));
    }
    for _ in 0..count {
        started.recv().await.unwrap();
    }
    for job in jobs.iter().step_by(2) {
        job.abort();
    }
    for (i, job) in jobs.into_iter().enumerate().rev() {
        let id = base + i + 1;
        match job.await {
            Ok((fired, late)) => {
                assert_eq!(fired, id);
                if i % 2 == 1 {
                    r.latency.push(late);
                }
                r.completed += 1;
                r.sum += fired as u64;
            }
            Err(err) => {
                assert!(i % 2 == 0 && err.is_cancelled());
                r.cancelled += 1;
                r.sum += id as u64;
            }
        }
    }
    r
}

async fn timers(p: usize, n: usize) -> Run {
    let mut r = Run::new(4 * p * n);
    for wave in 0..n {
        let (ready, mut started) = channel(p);
        let mut jobs = Vec::with_capacity(p);
        let mut gates = Vec::with_capacity(p);
        for x in 0..p {
            jobs.push(tokio::spawn(timer_producer(
                8 * (wave * p + x),
                ready.clone(),
            )));
        }
        for _ in 0..p {
            gates.push(started.recv().await.unwrap());
        }
        let deadline = Instant::now() + Duration::from_millis(10);
        for gate in gates {
            gate.send(deadline).await.unwrap();
        }
        for job in jobs.into_iter().rev() {
            let b = job.await.unwrap();
            r.latency.extend(b.latency);
            r.sum += b.sum;
            r.cancelled += b.cancelled;
            r.completed += b.completed + 1;
        }
    }
    assert!(r.cancelled > 0);
    r
}

struct Request {
    value: u64,
    reply: Sender<u64>,
}

async fn reply(p: usize, n: usize) -> Run {
    let origin = Instant::now();
    let mut r = Run::new(p * n);
    let mut next: Option<Sender<Request>> = None;
    let mut hops = Vec::with_capacity(3);
    for _ in 0..3 {
        let (tx, mut rx) = channel::<Request>(CAP);
        hops.push(tokio::spawn(async move {
            for _ in 0..p * n {
                let mut req = rx.recv().await.unwrap();
                req.value += 1;
                match &next {
                    Some(to) => to.send(req).await.unwrap(),
                    None => req.reply.send(req.value).await.unwrap(),
                }
            }
        }));
        next = Some(tx);
    }
    let first = next.unwrap();
    let mut clients = Vec::with_capacity(p);
    for x in 0..p {
        let tx = first.clone();
        clients.push(tokio::spawn(async move {
            let (reply, mut answers) = channel(1);
            let mut lat = Vec::with_capacity(n);
            let mut sum = 0;
            for seq in 1..=n {
                let id = (x * n + seq) as u64;
                let start = now(origin);
                tx.send(Request {
                    value: id,
                    reply: reply.clone(),
                })
                .await
                .unwrap();
                let answer = answers.recv().await.unwrap();
                lat.push(now(origin) - start);
                assert_eq!(answer, id + 3);
                sum += answer;
            }
            (sum, lat)
        }));
    }
    for client in clients.into_iter().rev() {
        let (sum, lat) = client.await.unwrap();
        r.latency.extend(lat);
        r.sum += sum;
        r.completed += 1;
    }
    for hop in hops {
        hop.await.unwrap();
        r.completed += 1;
    }
    r
}

async fn run(mode: &str, p: usize, n: usize) -> Run {
    match mode {
        "fanout" => fanout(p, n).await,
        "cancel" => cancel(p, n).await,
        "timers" => timers(p, n).await,
        "reply" => reply(p, n).await,
        _ => panic!("unknown family"),
    }
}

fn perf(cmd: &[u8]) {
    OpenOptions::new()
        .write(true)
        .open("perf.ctl")
        .unwrap()
        .write_all(cmd)
        .unwrap();
    let mut ack = [0; 5];
    File::open("perf.ack")
        .unwrap()
        .read_exact(&mut ack)
        .unwrap();
    assert_eq!(&ack, b"ack\n\0");
}
async fn benchmark() {
    let args: Vec<_> = env::args().collect();
    if args[1] == "smoke" {
        let mut values = Vec::new();
        for (mode, n) in [("fanout", 16), ("cancel", 1), ("timers", 1), ("reply", 16)] {
            for p in [1, 4, 16, 64] {
                let r = run(mode, p, n).await;
                values.push(format!(r#""{mode}-p{p}":{}"#, r.digest()));
            }
        }
        println!("{{{}}}", values.join(","));
        return;
    }
    let p = args[2].parse().unwrap();
    let n = args[3].parse().unwrap();
    let window = args.get(4).is_some_and(|s| s == "--perf");
    if window {
        perf(b"enable\n");
    }
    let start = Instant::now();
    let r = run(&args[1], p, n).await;
    let elapsed = now(start);
    if window {
        perf(b"disable\n");
    }
    println!(
        r#"{{"messages":{},"digest":{},"total_ns":{},"settled":{},"completed":{},"cancelled":{},"dropped":{},"latency_ns":{:?}}}"#,
        r.latency.len(),
        r.digest(),
        elapsed,
        r.completed + r.cancelled,
        r.completed,
        r.cancelled,
        r.dropped,
        r.latency
    );
}

#[tokio::main(flavor = "multi_thread", worker_threads = 4)]
async fn main() {
    // Keep the coordinating task on the same four workers as the producers.
    tokio::spawn(benchmark()).await.unwrap();
}
