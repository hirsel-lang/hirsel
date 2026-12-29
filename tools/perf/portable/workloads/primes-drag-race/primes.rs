// Faithful Sieve of Eratosthenes in safe Rust matching Dave Plummer's Primes Drag Race
// (algorithm=base, faithful=yes, bits=1 and bits=8, single- and multi-threaded).
use std::env;
use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::process;
use std::thread;
use std::time::{Duration, Instant};

fn isqrt_u64(n: u64) -> u64 {
    if n < 2 {
        return n;
    }
    let mut x = n;
    let mut y = (x + 1) >> 1;
    while y < x {
        x = y;
        y = (x + n / x) >> 1;
    }
    x
}

fn expected_primes(limit: u64) -> Option<u64> {
    match limit {
        10 => Some(4),
        100 => Some(25),
        1000 => Some(168),
        10000 => Some(1229),
        100000 => Some(9592),
        1000000 => Some(78498),
        10000000 => Some(664579),
        100000000 => Some(5761455),
        _ => None,
    }
}

fn digest_mix(primes: u64, prime_sum: u64, sample_acc: u64) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    h = (h ^ primes).wrapping_mul(0x100000001b3u64);
    h = (h ^ prime_sum).wrapping_mul(0x100000001b3u64);
    h = (h ^ sample_acc).wrapping_mul(0x100000001b3u64);
    h
}

struct BitSieve {
    limit: u64,
    half: usize,
    words: Vec<u64>,
}

impl BitSieve {
    fn new(limit: u64) -> Self {
        let half = ((limit + 1) >> 1) as usize;
        let word_count = (half + 63) >> 6;
        Self {
            limit,
            half,
            words: vec![0u64; word_count],
        }
    }

    #[inline(never)]
    fn run_sieve(&mut self) {
        let half = self.half;
        let qh = (isqrt_u64(self.limit) >> 1) as usize;
        let words = &mut self.words;
        let mut factorh: usize = 1;
        while factorh <= qh {
            let mut i = factorh;
            while i <= qh {
                if (words[i >> 6] & (1u64 << (i & 63))) == 0 {
                    break;
                }
                i += 1;
            }
            if i > qh {
                break;
            }
            let factor = (i << 1) + 1;
            factorh = i + 1;
            let mut idx = (factor * factor) >> 1;
            while idx < half {
                words[idx >> 6] |= 1u64 << (idx & 63);
                idx += factor;
            }
        }
    }

    #[inline(always)]
    fn is_prime_odd(&self, idx: usize) -> bool {
        (self.words[idx >> 6] & (1u64 << (idx & 63))) == 0
    }

    fn sample(&self) -> u64 {
        let half = self.half;
        if half <= 1 {
            return 0;
        }
        let a = if self.is_prime_odd(1) { 1 } else { 0 };
        let b = if self.is_prime_odd(half / 3) { 2 } else { 0 };
        let c = if self.is_prime_odd((half * 2) / 3) { 4 } else { 0 };
        let d = if self.is_prime_odd(half - 1) { 8 } else { 0 };
        let e_idx = if half > 9 { half - 9 } else { 1 };
        let e = if self.is_prime_odd(e_idx) { 16 } else { 0 };
        a | b | c | d | e
    }

    fn count_primes(&self) -> u64 {
        if self.limit < 2 {
            return 0;
        }
        let mut count = 1u64;
        for i in 1..self.half {
            if self.is_prime_odd(i) {
                count += 1;
            }
        }
        count
    }

    fn sum_primes(&self) -> u64 {
        if self.limit < 2 {
            return 0;
        }
        let mut total = 2u64;
        for i in 1..self.half {
            if self.is_prime_odd(i) {
                total += ((i as u64) << 1) + 1;
            }
        }
        total
    }
}

struct ByteSieve {
    limit: u64,
    half: usize,
    flags: Vec<u8>,
}

impl ByteSieve {
    fn new(limit: u64) -> Self {
        let half = ((limit + 1) >> 1) as usize;
        Self {
            limit,
            half,
            flags: vec![0u8; half],
        }
    }

    #[inline(never)]
    fn run_sieve(&mut self) {
        let half = self.half;
        let qh = (isqrt_u64(self.limit) >> 1) as usize;
        let flags = &mut self.flags;
        let mut factorh: usize = 1;
        while factorh <= qh {
            let mut i = factorh;
            while i <= qh {
                if flags[i] == 0 {
                    break;
                }
                i += 1;
            }
            if i > qh {
                break;
            }
            let factor = (i << 1) + 1;
            factorh = i + 1;
            let mut idx = (factor * factor) >> 1;
            while idx < half {
                flags[idx] = 1;
                idx += factor;
            }
        }
    }

    #[inline(always)]
    fn is_prime_odd(&self, idx: usize) -> bool {
        self.flags[idx] == 0
    }

    fn sample(&self) -> u64 {
        let half = self.half;
        if half <= 1 {
            return 0;
        }
        let a = if self.is_prime_odd(1) { 1 } else { 0 };
        let b = if self.is_prime_odd(half / 3) { 2 } else { 0 };
        let c = if self.is_prime_odd((half * 2) / 3) { 4 } else { 0 };
        let d = if self.is_prime_odd(half - 1) { 8 } else { 0 };
        let e_idx = if half > 9 { half - 9 } else { 1 };
        let e = if self.is_prime_odd(e_idx) { 16 } else { 0 };
        a | b | c | d | e
    }

    fn count_primes(&self) -> u64 {
        if self.limit < 2 {
            return 0;
        }
        let mut count = 1u64;
        for i in 1..self.half {
            if self.is_prime_odd(i) {
                count += 1;
            }
        }
        count
    }

    fn sum_primes(&self) -> u64 {
        if self.limit < 2 {
            return 0;
        }
        let mut total = 2u64;
        for i in 1..self.half {
            if self.is_prime_odd(i) {
                total += ((i as u64) << 1) + 1;
            }
        }
        total
    }
}

fn run_worker(bits: u64, limit: u64, deadline: Instant, fixed_count: u64) -> (u64, u64) {
    let mut passes = 0u64;
    let mut acc = 0u64;
    if fixed_count > 0 {
        if bits == 1 {
            for _ in 0..fixed_count {
                let mut s = BitSieve::new(limit);
                s.run_sieve();
                acc = acc.wrapping_add(s.sample());
            }
        } else {
            for _ in 0..fixed_count {
                let mut s = ByteSieve::new(limit);
                s.run_sieve();
                acc = acc.wrapping_add(s.sample());
            }
        }
        passes = fixed_count;
    } else if bits == 1 {
        while Instant::now() < deadline {
            let mut s = BitSieve::new(limit);
            s.run_sieve();
            acc = acc.wrapping_add(s.sample());
            passes += 1;
        }
    } else {
        while Instant::now() < deadline {
            let mut s = ByteSieve::new(limit);
            s.run_sieve();
            acc = acc.wrapping_add(s.sample());
            passes += 1;
        }
    }
    (passes, acc)
}

fn verify_sieve(bits: u64, limit: u64) -> (u64, u64) {
    let (primes, prime_sum) = if bits == 1 {
        let mut s = BitSieve::new(limit);
        s.run_sieve();
        (s.count_primes(), s.sum_primes())
    } else {
        let mut s = ByteSieve::new(limit);
        s.run_sieve();
        (s.count_primes(), s.sum_primes())
    };
    if let Some(exp) = expected_primes(limit) {
        if primes != exp {
            eprintln!("prime count mismatch for limit {limit}: got {primes}, expected {exp}");
            process::exit(1);
        }
    }
    (primes, prime_sum)
}

fn toggle_perf(ctl_path: &str, ack_path: &str, command: &[u8]) {
    let mut ctl = OpenOptions::new()
        .write(true)
        .open(ctl_path)
        .expect("perf.ctl");
    ctl.write_all(command).expect("perf.ctl write");
    drop(ctl);
    let mut ack = OpenOptions::new()
        .read(true)
        .open(ack_path)
        .expect("perf.ack");
    let mut got = [0u8; 5];
    ack.read_exact(&mut got).expect("perf.ack read");
    assert_eq!(&got, b"ack\n\0", "perf.ack value");
}

fn execute_run(
    bits: u64,
    threads: u64,
    seconds: u64,
    passes: u64,
    limit: u64,
    label: &str,
    as_json: bool,
    perf_fifo: Option<(&str, &str)>,
) {
    let t0 = Instant::now();
    let deadline = t0 + Duration::from_secs(seconds);
    if let Some((ctl, ack)) = perf_fifo {
        toggle_perf(ctl, ack, b"enable\n");
    }
    let (total_passes, total_acc) = if threads <= 1 {
        run_worker(bits, limit, deadline, passes)
    } else {
        let base = passes / threads;
        let rem = passes % threads;
        let mut handles = Vec::with_capacity(threads as usize);
        for i in 0..threads {
            let chunk = if passes > 0 {
                base + if i < rem { 1 } else { 0 }
            } else {
                0
            };
            handles.push(thread::spawn(move || run_worker(bits, limit, deadline, chunk)));
        }
        let mut tp = 0u64;
        let mut ta = 0u64;
        for h in handles {
            let (p, a) = h.join().expect("worker panicked");
            tp += p;
            ta = ta.wrapping_add(a);
        }
        (tp, ta)
    };

    if let Some((ctl, ack)) = perf_fifo {
        toggle_perf(ctl, ack, b"disable\n");
    }
    let elapsed_ns = t0.elapsed().as_nanos() as u64;
    let (primes, prime_sum) = verify_sieve(bits, limit);
    let dig = digest_mix(primes, prime_sum, total_acc);

    if passes > 0 && as_json {
        println!(
            "{{\"mode\":\"bits{bits}\",\"bits\":{bits},\"threads\":{threads},\"limit\":{limit},\"passes\":{total_passes},\"primes\":{primes},\"prime_sum\":{prime_sum},\"digest\":\"{dig:016x}\",\"kernel_ns\":{elapsed_ns}}}"
        );
    } else if passes > 0 {
        println!(
            "{label};{total_passes};{:.6};{threads};algorithm=base,faithful=yes,bits={bits} primes={primes} prime_sum={prime_sum} digest={dig:016x}",
            elapsed_ns as f64 / 1e9
        );
    } else {
        println!(
            "{label};{total_passes};{:.6};{threads};algorithm=base,faithful=yes,bits={bits}",
            elapsed_ns as f64 / 1e9
        );
    }
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.first().map(|s| s.as_str()) == Some("check") {
        for b in [1u64, 8u64] {
            let (primes, prime_sum) = verify_sieve(b, 1_000_000);
            let acc = if b == 1 {
                let mut s = BitSieve::new(1_000_000);
                s.run_sieve();
                s.sample()
            } else {
                let mut s = ByteSieve::new(1_000_000);
                s.run_sieve();
                s.sample()
            };
            println!(
                "bits{b} {primes} {prime_sum} {:016x}",
                digest_mix(primes, prime_sum, acc)
            );
        }
        return;
    }

    let mut bits = 1u64;
    let mut threads = 1u64;
    let mut seconds = 5u64;
    let mut passes = 0u64;
    let mut limit = 1_000_000u64;
    let mut label = String::new();
    let mut run_all = false;
    let mut as_json = false;
    let mut perf_ctl: Option<String> = None;
    let mut perf_ack: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--bits" => {
                bits = args[i + 1].parse().expect("invalid --bits");
                i += 2;
            }
            "--threads" | "-t" => {
                threads = args[i + 1].parse().expect("invalid --threads");
                i += 2;
            }
            "--seconds" | "-s" => {
                seconds = args[i + 1].parse().expect("invalid --seconds");
                i += 2;
            }
            "--passes" | "-p" => {
                passes = args[i + 1].parse().expect("invalid --passes");
                i += 2;
            }
            "--limit" | "-l" => {
                limit = args[i + 1].parse().expect("invalid --limit");
                i += 2;
            }
            "--label" => {
                label = args[i + 1].clone();
                i += 2;
            }
            "--all" => {
                run_all = true;
                i += 1;
            }
            "--json" => {
                as_json = true;
                i += 1;
            }
            "--perf-fifo" => {
                perf_ctl = Some(args[i + 1].clone());
                perf_ack = Some(args[i + 2].clone());
                i += 3;
            }
            other => {
                eprintln!("unknown argument: {other}");
                process::exit(2);
            }
        }
    }

    if run_all {
        execute_run(1, 1, seconds, 0, limit, "rust_bits1", false, None);
        execute_run(8, 1, seconds, 0, limit, "rust_bits8", false, None);
        if threads > 1 {
            execute_run(1, threads, seconds, 0, limit, "rust_bits1_mt", false, None);
            execute_run(8, threads, seconds, 0, limit, "rust_bits8_mt", false, None);
        }
        return;
    }

    if label.is_empty() {
        label = format!("rust_bits{bits}{}", if threads > 1 { "_mt" } else { "" });
    }
    execute_run(
        bits,
        threads,
        seconds,
        passes,
        limit,
        &label,
        as_json,
        perf_ctl.as_deref().zip(perf_ack.as_deref()),
    );
}
