use governor::clock::Clock;
use governor::middleware::NoOpMiddleware;
use governor::nanos::Nanos;
use governor::state::keyed::HashMapStateStore;
use governor::state::{InMemoryState, NotKeyed};
use governor::{Quota, RateLimiter};
use std::convert::TryInto;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::num::NonZeroU32;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Barrier};
use std::time::{Duration, Instant};

const COUNT: usize = 131072;
const WAVE: usize = 256;
const BURST: u32 = 8;
const INTERVAL: u64 = 1_000_000;

fn next(seed: &mut u64) -> u64 {
    *seed = seed.wrapping_add(0x9e3779b97f4a7c15);
    let mut x = *seed;
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
    x ^ (x >> 31)
}

fn generate() {
    for keys in [1, 1000, 100000] {
        let mut total = 0u64;
        let cdf: Vec<_> = (1..=keys)
            .map(|k| {
                total += (1u64 << 48) / k;
                total
            })
            .collect();
        for shape in ["uniform", "zipf"] {
            let mut out = Vec::with_capacity(COUNT * 24);
            let mut seed = 0x47435241;
            let mut at = 10 * INTERVAL;
            for epoch in 0..COUNT / WAVE {
                let delta = match epoch % 16 {
                    0..=3 => 1,
                    4..=7 => INTERVAL / 3,
                    8..=13 => INTERVAL,
                    _ => 12 * INTERVAL,
                };
                at += delta;
                let batch = next(&mut seed);
                for _ in 0..WAVE {
                    let random = next(&mut seed);
                    let key = if shape == "uniform" {
                        random % keys
                    } else {
                        cdf.partition_point(|v| *v <= random % total) as u64
                    };
                    let cost: u64 = match next(&mut (batch ^ key)) % 32 {
                        0 => 9,
                        1 => 8,
                        2..=4 => 3,
                        5..=10 => 2,
                        _ => 1,
                    };
                    for x in [key, at, cost] {
                        out.extend_from_slice(&x.to_le_bytes());
                    }
                }
            }
            fs::write(format!("{}-{}", keys, shape), out).unwrap();
        }
    }
}

#[derive(Clone, Copy)]
struct Request {
    key: u64,
    at: u64,
    cost: u32,
}

fn load(name: &str) -> Vec<Request> {
    let bytes = fs::read(name).unwrap();
    assert_eq!(bytes.len(), COUNT * 24);
    bytes
        .chunks_exact(24)
        .map(|r| {
            let word = |i| u64::from_le_bytes(r[i..i + 8].try_into().unwrap());
            Request {
                key: word(0),
                at: word(8),
                cost: word(16).try_into().unwrap(),
            }
        })
        .collect()
}

#[derive(Clone, Debug, Default)]
struct Fake(Arc<AtomicU64>);
impl Clock for Fake {
    type Instant = Nanos;
    fn now(&self) -> Nanos {
        self.0.load(Ordering::Acquire).into()
    }
}
impl Fake {
    fn set(&self, ns: u64) {
        self.0.store(ns, Ordering::Release);
    }
}

type Direct = RateLimiter<NotKeyed, InMemoryState, Fake, NoOpMiddleware<Nanos>>;
type Keyed = RateLimiter<u64, HashMapStateStore<u64>, Fake, NoOpMiddleware<Nanos>>;
type Verdict = Result<Result<(), governor::NotUntil<Nanos>>, governor::InsufficientCapacity>;

fn quota() -> Quota {
    Quota::with_period(Duration::from_nanos(INTERVAL))
        .unwrap()
        .allow_burst(NonZeroU32::new(BURST).unwrap())
}
fn wait(result: Verdict, now: u64) -> u64 {
    match result {
        Err(_) => u64::MAX,
        Ok(Ok(())) => 0,
        Ok(Err(until)) => until.wait_time_from(now.into()).as_nanos() as u64,
    }
}
fn direct(g: &Direct, cost: u32, at: u64) -> u64 {
    wait(
        if cost == 1 {
            Ok(g.check())
        } else {
            g.check_n(NonZeroU32::new(cost).unwrap())
        },
        at,
    )
}
fn keyed(g: &Keyed, r: Request) -> u64 {
    wait(
        if r.cost == 1 {
            Ok(g.check_key(&r.key))
        } else {
            g.check_key_n(&r.key, NonZeroU32::new(r.cost).unwrap())
        },
        r.at,
    )
}
fn edges() {
    assert!(Quota::with_period(Duration::ZERO).is_none());
    assert!(NonZeroU32::new(0).is_none());
    let clock = Fake::default();
    let g = Direct::new(quota(), InMemoryState::default(), clock.clone());
    for (stamp, cost, expected) in [
        (0, 9, u64::MAX),
        (0, 8, 0),
        (999999, 1, 1),
        (0, 1, 1),
        (1000000, 1, 0),
    ] {
        let at = clock.now().as_u64().max(stamp);
        clock.set(at);
        assert_eq!(direct(&g, cost, at), expected);
    }
}

struct Window(Vec<String>);
impl Window {
    fn control(&self, cmd: &[u8]) {
        if self.0.is_empty() {
            return;
        }
        let mut ctl = OpenOptions::new().write(true).open(&self.0[0]).unwrap();
        ctl.write_all(cmd).unwrap();
        drop(ctl);
        let mut ack = [0; 5];
        File::open(&self.0[1])
            .unwrap()
            .read_exact(&mut ack)
            .unwrap();
        assert_eq!(&ack, b"ack\n\0");
    }
    fn measure(&self, f: impl FnOnce()) -> u128 {
        self.control(b"enable\n");
        let start = Instant::now();
        f();
        let ns = start.elapsed().as_nanos();
        self.control(b"disable\n");
        ns
    }
}

fn serial(mode: &str, rows: &[Request], keys: u64, w: &Window) -> (Vec<u64>, u128) {
    let clock = Fake::default();
    let mut waits = vec![0; COUNT];
    let ns = if mode == "keyed" {
        let g = Keyed::hashmap_with_clock(quota(), clock.clone());
        for key in 0..keys {
            g.check_key(&key).unwrap();
        }
        w.measure(|| {
            for (r, answer) in rows.iter().zip(&mut waits) {
                clock.set(r.at);
                *answer = keyed(&g, *r);
            }
        })
    } else {
        let g = Direct::new(quota(), InMemoryState::default(), clock.clone());
        g.check().unwrap();
        let mut now = 0;
        w.measure(|| {
            for (r, answer) in rows.iter().zip(&mut waits) {
                now = now.max(r.at);
                clock.set(now);
                let delay = direct(&g, r.cost, now);
                *answer = match mode {
                    "direct" => delay,
                    "take" => {
                        if delay == 0 {
                            0
                        } else {
                            u64::MAX
                        }
                    }
                    "reserve" if delay == u64::MAX => u64::MAX,
                    "reserve" => {
                        if delay != 0 {
                            now += delay;
                            clock.set(now);
                            assert_eq!(direct(&g, r.cost, now), 0);
                        }
                        now - r.at
                    }
                    _ => panic!("unknown mode"),
                };
            }
        })
    };
    (waits, ns)
}

fn parallel(rows: &[Request], keys: u64, n: usize, w: &Window) -> (Vec<u64>, u128) {
    let clock = Fake::default();
    let shards: Vec<_> = (0..n)
        .map(|_| Keyed::hashmap_with_clock(quota(), clock.clone()))
        .collect();
    for key in 0..keys {
        shards[key as usize % n].check_key(&key).unwrap();
    }
    let gate = Barrier::new(n + 1);
    let mut answers = vec![vec![0u64; COUNT / n]; n];
    let ns = std::thread::scope(|s| {
        for (id, output) in answers.iter_mut().enumerate() {
            let (gate, shards) = (&gate, &shards);
            s.spawn(move || {
                gate.wait();
                for base in (0..COUNT).step_by(WAVE) {
                    gate.wait();
                    for i in (base + id..base + WAVE).step_by(n) {
                        let r = rows[i];
                        output[i / n] = keyed(&shards[r.key as usize % n], r);
                    }
                    gate.wait();
                }
            });
        }
        gate.wait();
        w.measure(|| {
            for wave in rows.chunks_exact(WAVE) {
                clock.set(wave[0].at);
                gate.wait();
                gate.wait();
            }
        })
    });
    let mut waits = vec![0; COUNT];
    let mut counts = vec![0; keys as usize];
    let mut denial = vec![0; keys as usize];
    for base in (0..COUNT).step_by(WAVE) {
        for i in base..base + WAVE {
            let key = rows[i].key as usize;
            let delay = answers[i % n][i / n];
            if delay == 0 {
                counts[key] += 1;
            } else {
                assert!(denial[key] == 0 || denial[key] == delay);
                denial[key] = delay;
            }
        }
        for i in base..base + WAVE {
            let key = rows[i].key as usize;
            if counts[key] != 0 {
                counts[key] -= 1;
            } else {
                assert_ne!(denial[key], 0);
                waits[i] = denial[key];
            }
        }
        for r in &rows[base..base + WAVE] {
            denial[r.key as usize] = 0;
        }
    }
    let mut due = vec![0u64; keys as usize];
    for (r, delay) in rows.iter().zip(&waits) {
        if *delay == 0 {
            let state = &mut due[r.key as usize];
            *state = (*state).max(r.at) + u64::from(r.cost) * INTERVAL;
        }
    }
    let at = clock.now().as_u64();
    for (key, time) in due.into_iter().enumerate() {
        let probe = Request {
            key: key as u64,
            at,
            cost: BURST,
        };
        assert_eq!(keyed(&shards[key % n], probe), time.saturating_sub(at));
    }
    (waits, ns)
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    edges();
    if args[0] == "generate" {
        return generate();
    }
    let mode = &args[0];
    let keys = args[1].split_once('-').unwrap().0.parse().unwrap();
    let rows = load(&args[1]);
    let n: usize = args[2].parse().unwrap();
    let w = Window(if args.len() == 4 {
        vec![]
    } else {
        assert_eq!(args[4], "--perf-fifo");
        args[5..].to_vec()
    });
    let (waits, ns) = if n == 1 {
        serial(mode, &rows, keys, &w)
    } else {
        assert!(mode == "keyed" && (n == 4 || n == 8));
        parallel(&rows, keys, n, &w)
    };
    let mut result = vec![0u8; COUNT / 8];
    let mut cells = vec![0u64; keys as usize];
    for (i, &wait) in waits.iter().enumerate() {
        let r = rows[i];
        if wait == 0 || (mode == "reserve" && wait != u64::MAX) {
            result[i / 8] |= 1 << (i % 8);
            let k = if mode == "keyed" { r.key as usize } else { 0 };
            cells[k] += u64::from(r.cost);
            assert!(cells[k] <= u64::from(BURST) + (r.at + wait - rows[0].at) / INTERVAL);
        }
        result.extend_from_slice(&wait.to_le_bytes());
    }
    if args[3] == "check" {
        return std::io::stdout().write_all(&result).unwrap();
    }
    let mut hash = Command::new("sha256sum")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    hash.stdin.take().unwrap().write_all(&result).unwrap();
    let response = hash.wait_with_output().unwrap();
    assert!(response.status.success());
    let digest = String::from_utf8(response.stdout).unwrap();
    println!(
        "{{\"ops\":{},\"kernel_ns\":{},\"cells\":{},\"sha256\":\"{}\"}}",
        COUNT,
        ns,
        cells.iter().sum::<u64>(),
        &digest[..64]
    );
}
