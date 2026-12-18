use std::env;
use std::hint;
use std::process;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};

pub const MAX_KEY_LEN: usize = 48;
pub const POLL_FIXED_ITERS: u32 = 64;
pub const POLL_ADAPT_MIN: u32 = 0;
pub const POLL_ADAPT_INIT: u32 = 16;
pub const POLL_ADAPT_MAX: u32 = 256;

#[cfg(target_os = "linux")]
unsafe extern "C" {
    fn sched_setaffinity(pid: i32, cpusetsize: usize, mask: *const u64) -> i32;
    fn syscall(num: i64, ...) -> i64;
}

#[cfg(target_os = "linux")]
pub struct FutexGate {
    val: AtomicU32,
}

#[cfg(target_os = "linux")]
impl FutexGate {
    pub fn new() -> Self {
        Self {
            val: AtomicU32::new(0),
        }
    }

    pub fn wait_for(&self, target: u32) {
        const SYS_FUTEX: i64 = 202;
        const FUTEX_WAIT_PRIVATE: i32 = 128;
        loop {
            let cur = self.val.load(Ordering::Acquire);
            if cur >= target {
                return;
            }
            unsafe {
                syscall(
                    SYS_FUTEX,
                    self.val.as_ptr(),
                    FUTEX_WAIT_PRIVATE,
                    cur,
                    std::ptr::null::<u8>(),
                    std::ptr::null::<u8>(),
                    0u32,
                );
            }
        }
    }

    pub fn open(&self, target: u32) {
        const SYS_FUTEX: i64 = 202;
        const FUTEX_WAKE_PRIVATE: i32 = 129;
        self.val.store(target, Ordering::Release);
        unsafe {
            syscall(
                SYS_FUTEX,
                self.val.as_ptr(),
                FUTEX_WAKE_PRIVATE,
                i32::MAX,
                std::ptr::null::<u8>(),
                std::ptr::null::<u8>(),
                0u32,
            );
        }
    }
}

#[cfg(target_os = "linux")]
pub fn pin_current_thread(cpus: &[usize]) {
    let mut mask = [0u64; 2];
    for &cpu in cpus {
        if cpu < 128 {
            mask[cpu / 64] |= 1u64 << (cpu % 64);
        }
    }
    let rc = unsafe { sched_setaffinity(0, std::mem::size_of_val(&mask), mask.as_ptr()) };
    if rc != 0 {
        eprintln!("sched_setaffinity failed for {:?}: rc={}", cpus, rc);
        process::exit(2);
    }
}

#[cfg(not(target_os = "linux"))]
pub fn pin_current_thread(_cpus: &[usize]) {}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum WaitPolicy {
    Parked,
    FixedPoll,
    AdaptivePoll,
}

impl WaitPolicy {
    pub fn parse(s: &str) -> Self {
        match s {
            "parked" => Self::Parked,
            "fixed-poll" => Self::FixedPoll,
            "adaptive-poll" => Self::AdaptivePoll,
            _ => {
                eprintln!("unknown wait policy: {}", s);
                process::exit(2);
            }
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Parked => "parked",
            Self::FixedPoll => "fixed-poll",
            Self::AdaptivePoll => "adaptive-poll",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ClaimReply {
    FirstWin,
    Repeat,
    Refused,
}

pub struct CallerStats {
    pub first_start_ns: u64,
    pub finish_ns: u64,
    pub first_wins: u64,
    pub repeats: u64,
    pub refused: u64,
    pub errors: u64,
    pub win_xor: u64,
    pub win_sum: u64,
    pub first_lat_ns: Vec<u64>,
    pub repeat_lat_ns: Vec<u64>,
}

pub fn percentile(sorted: &[u64], num: usize, den: usize) -> u64 {
    if sorted.is_empty() {
        return 0;
    }
    let idx = ((sorted.len() * num + den - 1) / den)
        .saturating_sub(1)
        .min(sorted.len() - 1);
    sorted[idx]
}

pub fn recv_with_policy<T>(rx: &Receiver<T>, policy: WaitPolicy, budget: &mut u32) -> Option<T> {
    match policy {
        WaitPolicy::Parked => rx.recv().ok(),
        WaitPolicy::FixedPoll => {
            for _ in 0..POLL_FIXED_ITERS {
                match rx.try_recv() {
                    Ok(v) => return Some(v),
                    Err(TryRecvError::Disconnected) => return None,
                    Err(TryRecvError::Empty) => hint::spin_loop(),
                }
            }
            rx.recv().ok()
        }
        WaitPolicy::AdaptivePoll => {
            let tries = *budget;
            for _ in 0..tries {
                match rx.try_recv() {
                    Ok(v) => {
                        *budget = ((*budget).max(1) * 2).min(POLL_ADAPT_MAX);
                        return Some(v);
                    }
                    Err(TryRecvError::Disconnected) => return None,
                    Err(TryRecvError::Empty) => hint::spin_loop(),
                }
            }
            *budget = (*budget / 2).max(POLL_ADAPT_MIN);
            rx.recv().ok()
        }
    }
}

#[inline]
pub fn mix64(x: u64) -> u64 {
    let mut z = x.wrapping_add(0x9e3779b97f4a7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    z ^ (z >> 31)
}

#[inline]
pub fn fnv1a(bytes: &[u8], seed: u64) -> u64 {
    let mut h = seed;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

#[inline]
pub fn key_hash1(bytes: &[u8]) -> u64 {
    fnv1a(bytes, 0xcbf29ce484222325)
}

#[inline]
pub fn key_hash2(bytes: &[u8]) -> u64 {
    fnv1a(bytes, 0x84222325cbf29ce4)
}

#[inline]
pub fn shard_hash(bytes: &[u8]) -> u64 {
    mix64(key_hash1(bytes))
}

pub fn make_key(domain: u64, epoch_salt: u64, a: u64, b: u64) -> Vec<u8> {
    let w0 = mix64(domain ^ epoch_salt ^ 0x6b65792f76310001);
    let w1 = mix64(a ^ w0);
    let w2 = mix64(b ^ w1);
    let w3 = mix64(w1 ^ w2.rotate_left(13));
    let w4 = mix64(w2 ^ w3 ^ 0x55aa55aa55aa55aa);
    let w5 = mix64(w3 ^ w4);
    let klen = 24 + (w0 % 25) as usize;
    let mut out = Vec::with_capacity(klen);
    out.extend_from_slice(b"claim/k/");
    let words = [w1, w2, w3, w4, w5];
    let mut rem = klen - 8;
    for &w in &words {
        let take = rem.min(8);
        out.extend_from_slice(&w.to_le_bytes()[..take]);
        rem -= take;
        if rem == 0 {
            break;
        }
    }
    out
}

pub fn make_collision_keys(count: usize) -> Vec<Vec<u8>> {
    let mut keys = Vec::with_capacity(count);
    let prefix = b"claim/collide/shared-pfx";
    for i in 0..count {
        let mut k = Vec::with_capacity(42);
        k.extend_from_slice(prefix);
        let group = (i / 4) as u64;
        let variant = (i % 4) as u8;
        match variant {
            0 => {
                k.extend_from_slice(&group.to_le_bytes());
            }
            1 => {
                let mut g = group.to_le_bytes();
                g[7] ^= 0x01;
                k.extend_from_slice(&g);
            }
            2 => {
                k.extend_from_slice(&group.to_le_bytes());
                k.push(0x41);
            }
            _ => {
                k.extend_from_slice(&group.to_le_bytes());
                k.extend_from_slice(b"/tail-ext");
            }
        }
        keys.push(k);
    }
    keys
}

pub fn make_skew_pool(count: usize, epoch_salt: u64) -> Vec<Vec<u8>> {
    let mut pool = Vec::with_capacity(count);
    let mut nonce = 0u64;
    while pool.len() < count {
        let k = make_key(5, epoch_salt, pool.len() as u64, nonce);
        let h1 = key_hash1(&k);
        if (h1 & 15) == 0 && (mix64(h1) & 15) == 0 {
            pool.push(k);
        }
        nonce += 1;
    }
    pool
}

pub fn skew_wave_indices(wave: usize, w: usize, caller: usize) -> Vec<usize> {
    let mut idxs = Vec::new();
    match wave {
        0 | 1 | 6 => {
            for j in 0..w {
                idxs.push((j + caller) % w);
            }
        }
        2 => {
            for j in 0..w {
                idxs.push(w + ((j + caller) % w));
            }
        }
        3 => {
            for j in 0..(2 * w) {
                idxs.push((j + caller) % (2 * w));
            }
        }
        4 => {
            for j in 0..w {
                idxs.push(2 * w + ((j + caller) % w));
            }
        }
        _ => {
            for j in 0..(2 * w) {
                idxs.push(w + ((j + caller) % (2 * w)));
            }
        }
    }
    idxs
}

pub fn generate_mixed_keys(
    caller: u64,
    callers: u64,
    ops: usize,
    seed: u64,
    epoch_salt: u64,
) -> Vec<Vec<u8>> {
    let mut keys = Vec::with_capacity(ops);
    let wave_width = callers.max(4);
    for i in 0..ops as u64 {
        let r = mix64(
            seed ^ (caller + 1).wrapping_mul(0x9e3779b185ebca87)
                ^ i.wrapping_mul(0xc2b2ae3d27d4eb4f),
        ) % 100;
        let key = if r < 35 {
            let wave = i / 16;
            let slot = mix64(
                seed ^ wave.wrapping_mul(0x94d049bb133111eb)
                    ^ caller.wrapping_mul(0xbf58476d1ce4e5b9)
                    ^ i,
            ) % wave_width;
            make_key(1, epoch_salt, wave, slot)
        } else if r < 65 {
            let u = mix64(
                seed ^ caller.wrapping_mul(1315423911) ^ i.wrapping_mul(2654435761),
            ) % 100;
            let slot = if u < 60 { u % 8 } else { 8 + (u % 56) };
            make_key(2, epoch_salt, 0, slot)
        } else {
            make_key(3, epoch_salt, caller, i)
        };
        keys.push(key);
    }
    keys
}

pub fn generate_mode_keys(
    mode: &str,
    caller: u64,
    callers: u64,
    ops: usize,
    seed: u64,
    epoch_salt: u64,
) -> Vec<Vec<u8>> {
    match mode {
        "mixed" => generate_mixed_keys(caller, callers, ops, seed, epoch_salt),
        "collision" => {
            let pool = make_collision_keys(256);
            let mut keys = Vec::with_capacity(ops);
            for i in 0..ops {
                let idx = ((caller as usize * 31) + i) % pool.len();
                keys.push(pool[idx].clone());
            }
            keys
        }
        "pressure" => {
            let mut keys = Vec::with_capacity(ops);
            for i in 0..ops as u64 {
                if i % 3 == 0 {
                    keys.push(make_key(2, epoch_salt, 0, (i / 3) % 64));
                } else {
                    keys.push(make_key(3, epoch_salt, caller, i));
                }
            }
            keys
        }
        "storm" => {
            let mut keys = Vec::with_capacity(ops);
            for i in 0..ops as u64 {
                let slot = mix64(seed ^ caller.wrapping_mul(17) ^ i) % 64;
                keys.push(make_key(1, epoch_salt, 0, slot));
            }
            keys
        }
        "reset" => {
            let mut keys = Vec::with_capacity(ops);
            for i in 0..ops as u64 {
                let slot = ((caller * 64) + i) % 512;
                keys.push(make_key(4, epoch_salt, 0, slot));
            }
            keys
        }
        "skew" => Vec::new(),
        _ => {
            eprintln!("unknown mode: {}", mode);
            process::exit(2);
        }
    }
}

pub struct MultiWaveBarrier {
    callers: usize,
    arrived: Vec<AtomicUsize>,
    gates: Vec<FutexGate>,
}

impl MultiWaveBarrier {
    pub fn new(callers: usize, waves: usize) -> Self {
        let mut arrived = Vec::with_capacity(waves);
        let mut gates = Vec::with_capacity(waves);
        for _ in 0..waves {
            arrived.push(AtomicUsize::new(0));
            gates.push(FutexGate::new());
        }
        Self {
            callers,
            arrived,
            gates,
        }
    }

    pub fn wait(&self, wave: usize) {
        if self.arrived[wave].fetch_add(1, Ordering::AcqRel) + 1 == self.callers {
            self.gates[wave].open(1);
        } else {
            self.gates[wave].wait_for(1);
        }
    }
}

pub struct Config {
    pub arm: String,
    pub mode: String,
    pub callers: usize,
    pub ops: usize,
    pub warmup: usize,
    pub seed: u64,
    pub max_keys: usize,
    pub refuse_at: usize,
    pub shards: usize,
    pub owner_policy: WaitPolicy,
    pub caller_policy: WaitPolicy,
    pub dedicated_owner: bool,
    pub owner_cpu: usize,
    pub caller_cpus: Vec<usize>,
}

fn parse_cpus(s: &str) -> Vec<usize> {
    s.split(',')
        .filter(|x| !x.is_empty())
        .map(|x| x.parse::<usize>().expect("cpu int"))
        .collect()
}

pub fn parse_args() -> Config {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut cfg = Config {
        arm: "atomic".to_string(),
        mode: "mixed".to_string(),
        callers: 4,
        ops: 4000,
        warmup: 500,
        seed: 1,
        max_keys: 131072,
        refuse_at: 0,
        shards: 1,
        owner_policy: WaitPolicy::Parked,
        caller_policy: WaitPolicy::Parked,
        dedicated_owner: false,
        owner_cpu: 16,
        caller_cpus: vec![17, 18, 19],
    };
    let mut i = 0;
    while i < args.len() {
        let key = args[i].as_str();
        let val = args.get(i + 1).expect("missing arg value").as_str();
        match key {
            "--arm" => cfg.arm = val.to_string(),
            "--mode" => cfg.mode = val.to_string(),
            "--callers" => cfg.callers = val.parse().expect("callers"),
            "--ops" => cfg.ops = val.parse().expect("ops"),
            "--warmup" => cfg.warmup = val.parse().expect("warmup"),
            "--seed" => cfg.seed = val.parse().expect("seed"),
            "--max-keys" => cfg.max_keys = val.parse().expect("max-keys"),
            "--refuse-at" => cfg.refuse_at = val.parse().expect("refuse-at"),
            "--shards" => cfg.shards = val.parse().expect("shards"),
            "--owner-policy" => cfg.owner_policy = WaitPolicy::parse(val),
            "--caller-policy" => cfg.caller_policy = WaitPolicy::parse(val),
            "--dedicated-owner" => cfg.dedicated_owner = val == "1" || val == "true",
            "--owner-cpu" => cfg.owner_cpu = val.parse().expect("owner-cpu"),
            "--caller-cpus" => cfg.caller_cpus = parse_cpus(val),
            _ => {
                eprintln!("unknown flag: {}", key);
                process::exit(2);
            }
        }
        i += 2;
    }
    if cfg.shards != 1 {
        eprintln!("--shards must be 1 to preserve exact global two-generation semantics");
        process::exit(2);
    }
    if cfg.mode == "pressure" && cfg.refuse_at == 0 {
        cfg.refuse_at = cfg.max_keys;
    }
    cfg
}
