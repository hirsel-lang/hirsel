mod workload;

use std::cell::UnsafeCell;
use std::collections::HashSet;
use std::hint;
use std::process;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, SyncSender};
use std::sync::{Barrier, Mutex};
use std::thread;
use std::time::Instant;

use workload::{
    generate_mixed_keys, generate_mode_keys, key_hash1, key_hash2, make_skew_pool, mix64,
    parse_args, percentile, pin_current_thread, recv_with_policy, shard_hash, skew_wave_indices,
    CallerStats, ClaimReply, Config, Sample, MAX_KEY_LEN, POLL_ADAPT_INIT,
};

#[repr(C, align(64))]
struct AtomicSlot {
    state: AtomicU64,
    hash: UnsafeCell<u64>,
    len: UnsafeCell<u8>,
    key: UnsafeCell<[u8; MAX_KEY_LEN]>,
}

unsafe impl Sync for AtomicSlot {}

impl AtomicSlot {
    fn new() -> Self {
        Self {
            state: AtomicU64::new(0),
            hash: UnsafeCell::new(0),
            len: UnsafeCell::new(0),
            key: UnsafeCell::new([0u8; MAX_KEY_LEN]),
        }
    }
}

#[repr(C, align(64))]
struct CallerPin {
    state: AtomicU64,
}

impl CallerPin {
    fn new() -> Self {
        Self {
            state: AtomicU64::new(0),
        }
    }
}

struct AtomicClaimTable {
    tables: [Vec<AtomicSlot>; 2],
    mask: usize,
    max_keys: usize,
    refuse_at: usize,
    epoch_state: AtomicU64,
    reset_epoch: AtomicU64,
    counts: AtomicU64,
    rotations: AtomicU64,
    pins: Vec<CallerPin>,
    rotate_mu: Mutex<()>,
}

impl AtomicClaimTable {
    fn new(max_keys: usize, refuse_at: usize, callers: usize) -> Self {
        let cap = (max_keys.saturating_mul(2)).max(1024).next_power_of_two();
        let make_vec = || {
            let mut slots = Vec::with_capacity(cap);
            for _ in 0..cap {
                slots.push(AtomicSlot::new());
            }
            slots
        };
        let mut pins = Vec::with_capacity(callers);
        for _ in 0..callers {
            pins.push(CallerPin::new());
        }
        Self {
            tables: [make_vec(), make_vec()],
            mask: cap - 1,
            max_keys,
            refuse_at,
            epoch_state: AtomicU64::new(1u64 << 32),
            reset_epoch: AtomicU64::new(1),
            counts: AtomicU64::new(0),
            rotations: AtomicU64::new(0),
            pins,
            rotate_mu: Mutex::new(()),
        }
    }

    fn reset(&self) {
        let _guard = self.rotate_mu.lock().unwrap();
        let ep = self.reset_epoch.fetch_add(1, Ordering::AcqRel) + 1;
        self.epoch_state.store(ep << 32, Ordering::Release);
        self.counts.store(0, Ordering::Release);
        self.rotations.store(0, Ordering::Release);
    }

    fn rotations(&self) -> u64 {
        self.rotations.load(Ordering::Acquire)
    }

    #[inline]
    fn slot_tag(reset_ep: u64, gen_idx: u64) -> u64 {
        ((reset_ep & 0xfffff) << 42) | ((gen_idx & 0x3ffffffffff) << 2)
    }

    #[inline]
    fn lookup_readonly(
        slots: &[AtomicSlot],
        mask: usize,
        ready_tag: u64,
        writing_tag: u64,
        h: u64,
        key: &[u8],
    ) -> bool {
        let mut idx = (h as usize) & mask;
        for _ in 0..slots.len() {
            let slot = &slots[idx];
            loop {
                let st = slot.state.load(Ordering::Acquire);
                if st == ready_tag {
                    let sh = unsafe { *slot.hash.get() };
                    let sl = unsafe { *slot.len.get() } as usize;
                    if sh == h && sl == key.len() {
                        let stored =
                            unsafe { std::slice::from_raw_parts(slot.key.get().cast::<u8>(), sl) };
                        if stored == key {
                            return true;
                        }
                    }
                    break;
                }
                if st == writing_tag {
                    hint::spin_loop();
                    continue;
                }
                if (st & !3) != (ready_tag & !3) {
                    return false;
                }
                break;
            }
            idx = (idx + 1) & mask;
        }
        false
    }

    fn rotate_from(&self, expected_state: u64) {
        let _guard = self.rotate_mu.lock().unwrap();
        let cur = self.epoch_state.load(Ordering::Acquire);
        if cur != expected_state {
            return;
        }
        self.epoch_state.store(cur | 1, Ordering::SeqCst);
        for p in &self.pins {
            while p.state.load(Ordering::SeqCst) == cur {
                hint::spin_loop();
            }
        }
        let cur_adm = self.counts.load(Ordering::Acquire) >> 32;
        self.counts.store(cur_adm << 32, Ordering::Release);
        self.rotations.fetch_add(1, Ordering::AcqRel);
        let reset_ep = cur >> 32;
        let gen_idx = (cur & 0xffff_fffe) >> 1;
        let next_state = (reset_ep << 32) | ((gen_idx + 1) << 1);
        self.epoch_state.store(next_state, Ordering::SeqCst);
    }

    fn claim(&self, caller_id: usize, key: &[u8]) -> ClaimReply {
        let h = shard_hash(key);
        loop {
            let st_epoch = loop {
                let s = self.epoch_state.load(Ordering::Acquire);
                if (s & 1) != 0 {
                    hint::spin_loop();
                    continue;
                }
                self.pins[caller_id].state.store(s, Ordering::SeqCst);
                if self.epoch_state.load(Ordering::SeqCst) == s {
                    break s;
                }
                self.pins[caller_id].state.store(0, Ordering::Release);
            };

            let reset_ep = st_epoch >> 32;
            let gen_idx = (st_epoch & 0xffff_fffe) >> 1;
            let cur_tbl = &self.tables[(gen_idx as usize) & 1];
            let cur_base = Self::slot_tag(reset_ep, gen_idx);
            let cur_writing = cur_base | 1;
            let cur_ready = cur_base | 2;
            let cur_aborted = cur_base | 3;

            if gen_idx > 0 {
                let prev_tbl = &self.tables[((gen_idx - 1) as usize) & 1];
                let prev_base = Self::slot_tag(reset_ep, gen_idx - 1);
                if Self::lookup_readonly(prev_tbl, self.mask, prev_base | 2, prev_base | 1, h, key)
                {
                    self.pins[caller_id].state.store(0, Ordering::Release);
                    return ClaimReply::Repeat;
                }
            }

            if self.refuse_at > 0
                && ((self.counts.load(Ordering::Acquire) >> 32) as usize) >= self.refuse_at
            {
                let hit = Self::lookup_readonly(cur_tbl, self.mask, cur_ready, cur_writing, h, key);
                self.pins[caller_id].state.store(0, Ordering::Release);
                return if hit {
                    ClaimReply::Repeat
                } else {
                    ClaimReply::Refused
                };
            }

            let mut idx = (h as usize) & self.mask;
            let mut outcome: Option<ClaimReply> = None;
            let mut need_rotate = false;
            let mut retry = false;

            for _ in 0..cur_tbl.len() {
                let slot = &cur_tbl[idx];
                loop {
                    let st = slot.state.load(Ordering::Acquire);
                    if st == cur_ready {
                        let sh = unsafe { *slot.hash.get() };
                        let sl = unsafe { *slot.len.get() } as usize;
                        if sh == h && sl == key.len() {
                            let stored = unsafe {
                                std::slice::from_raw_parts(slot.key.get().cast::<u8>(), sl)
                            };
                            if stored == key {
                                outcome = Some(ClaimReply::Repeat);
                            }
                        }
                        break;
                    }
                    if st == cur_writing {
                        hint::spin_loop();
                        continue;
                    }
                    if st == cur_aborted {
                        retry = true;
                        break;
                    }
                    if slot
                        .state
                        .compare_exchange(st, cur_writing, Ordering::AcqRel, Ordering::Acquire)
                        .is_ok()
                    {
                        let mut packed = self.counts.load(Ordering::Acquire);
                        let res = loop {
                            let adm = (packed >> 32) as usize;
                            let cur = (packed & 0xffff_ffff) as usize;
                            if self.refuse_at > 0 && adm >= self.refuse_at {
                                break 2u8;
                            }
                            if cur >= self.max_keys {
                                break 1u8;
                            }
                            let next = (((adm + 1) as u64) << 32) | ((cur + 1) as u64);
                            match self.counts.compare_exchange_weak(
                                packed,
                                next,
                                Ordering::AcqRel,
                                Ordering::Acquire,
                            ) {
                                Ok(_) => break 0u8,
                                Err(actual) => packed = actual,
                            }
                        };
                        if res == 2 {
                            slot.state.store(cur_aborted, Ordering::Release);
                            outcome = Some(ClaimReply::Refused);
                            break;
                        }
                        if res == 1 {
                            slot.state.store(cur_aborted, Ordering::Release);
                            need_rotate = true;
                            break;
                        }
                        unsafe {
                            *slot.hash.get() = h;
                            *slot.len.get() = key.len() as u8;
                            let dst = &mut *slot.key.get();
                            dst[..key.len()].copy_from_slice(key);
                        }
                        slot.state.store(cur_ready, Ordering::Release);
                        outcome = Some(ClaimReply::FirstWin);
                        break;
                    }
                }
                if outcome.is_some() || need_rotate || retry {
                    break;
                }
                idx = (idx + 1) & self.mask;
            }

            self.pins[caller_id].state.store(0, Ordering::Release);
            if let Some(rep) = outcome {
                return rep;
            }
            if need_rotate {
                self.rotate_from(st_epoch);
            }
        }
    }
}

#[derive(Default)]
struct Service {
    requests: u64,
    replies: u64,
    wins: u64,
    repeats: u64,
    refused: u64,
    rotations: u64,
}

enum OwnerMsg {
    Claim { caller: usize, key: Vec<u8> },
    Reset(SyncSender<Service>),
    Stop,
}

fn serve(
    cfg: &Config,
    owner_rx: mpsc::Receiver<OwnerMsg>,
    replies: Vec<SyncSender<ClaimReply>>,
) -> Service {
    if cfg.dedicated_owner {
        pin_current_thread(&[cfg.owner_cpu]);
    }
    let owner_policy = cfg.owner_policy;
    let max_keys = cfg.max_keys;
    let refuse_at = cfg.refuse_at;
    let mut current: HashSet<Vec<u8>> = HashSet::with_capacity(max_keys.min(262144));
    let mut previous: HashSet<Vec<u8>> = HashSet::new();
    let mut admitted: usize = 0;
    let mut service = Service::default();
    let mut budget = POLL_ADAPT_INIT;
    while let Some(msg) = recv_with_policy(&owner_rx, owner_policy, &mut budget) {
        match msg {
            OwnerMsg::Claim { caller, key } => {
                service.requests += 1;
                let reply = if current.contains(&key)
                    || (!previous.is_empty() && previous.contains(&key))
                {
                    ClaimReply::Repeat
                } else if refuse_at > 0 && admitted >= refuse_at {
                    ClaimReply::Refused
                } else {
                    if current.len() >= max_keys {
                        previous = std::mem::take(&mut current);
                        service.rotations += 1;
                    }
                    current.insert(key);
                    admitted += 1;
                    ClaimReply::FirstWin
                };
                replies[caller].send(reply).unwrap();
                service.replies += 1;
                match reply {
                    ClaimReply::FirstWin => service.wins += 1,
                    ClaimReply::Repeat => service.repeats += 1,
                    ClaimReply::Refused => service.refused += 1,
                }
            }

            OwnerMsg::Reset(ack) => {
                current.clear();
                previous.clear();
                admitted = 0;
                ack.send(std::mem::take(&mut service)).unwrap();
            }
            OwnerMsg::Stop => return service,
        }
    }
    panic!("owner disconnected")
}

const STRIDE: usize = 1024;

fn run_caller(
    c: usize,
    cfg: &Config,
    origin: Instant,
    phase: &Barrier,
    progress: &Barrier,
    mut claim: impl FnMut(&mut Vec<u8>) -> ClaimReply,
) -> CallerStats {
    if cfg.dedicated_owner {
        pin_current_thread(&cfg.caller_cpus);
    }
    let salt = mix64(cfg.seed ^ 0x2222222222222222);
    let warm_salt = mix64(cfg.seed ^ 0x1111111111111111);
    let warm_keys = generate_mixed_keys(
        c as u64,
        cfg.callers as u64,
        cfg.warmup,
        cfg.seed,
        warm_salt,
    );
    let generate = || {
        generate_mode_keys(
            &cfg.mode,
            c as u64,
            cfg.callers as u64,
            cfg.ops,
            cfg.seed,
            salt,
        )
    };
    let mut keys = generate();
    let skew = cfg.mode == "skew";
    let pool = if skew {
        make_skew_pool(cfg.max_keys * 3, salt)
    } else {
        Vec::new()
    };
    for mut key in warm_keys {
        claim(&mut key);
    }
    let mut stats = CallerStats {
        samples: Vec::with_capacity(if skew { 9 * cfg.max_keys } else { cfg.ops }),
        first_lat_ns: Vec::with_capacity(cfg.ops),
        repeat_lat_ns: Vec::with_capacity(cfg.ops),
        ..Default::default()
    };
    phase.wait();
    phase.wait();
    for wave in 0..if skew { 7 } else { 1 } {
        if skew {
            keys = skew_wave_indices(wave, cfg.max_keys, c)
                .into_iter()
                .map(|idx| pool[idx].clone())
                .collect();
        }
        let (mut wf, mut wr, mut wref, mut wxor, mut wsum) = (0, 0, 0, 0, 0u64);
        for (i, key) in keys.iter_mut().enumerate() {
            let (h1, h2) = hint::black_box((key_hash1(key), key_hash2(key)));
            let t0 = Instant::now();
            let reply = claim(key);
            let t1 = Instant::now();
            let dt = (t1 - t0).as_nanos() as u64;
            stats.samples.push(Sample {
                start_ns: (t0 - origin).as_nanos() as u64,
                end_ns: (t1 - origin).as_nanos() as u64,
                won: reply == ClaimReply::FirstWin,
            });
            match reply {
                ClaimReply::FirstWin => {
                    wf += 1;
                    wxor ^= h1;
                    wsum = wsum.wrapping_add(h2);
                    stats.first_lat_ns.push(dt);
                }
                ClaimReply::Repeat => {
                    wr += 1;
                    stats.repeat_lat_ns.push(dt);
                }
                ClaimReply::Refused => wref += 1,
            }
            if !skew && cfg.callers > 1 && i + 1 < cfg.ops && (i + 1) % STRIDE == 0 {
                progress.wait();
            }
        }
        stats.first_wins += wf;
        stats.repeats += wr;
        stats.refused += wref;
        stats.win_xor ^= wxor;
        stats.win_sum = stats.win_sum.wrapping_add(wsum);
        if skew {
            eprintln!("SKEW_CALLER id={c} wave={wave} first={wf} rep={wr} ref={wref} xor={wxor} sum={wsum}");
            progress.wait();
        }
    }
    if cfg.mode == "reset" {
        phase.wait();
        phase.wait();
        let (mut first, mut rep, mut xor, mut sum) = (0, 0, 0, 0u64);
        let mut second = generate();
        for mut key in generate() {
            let (h1, h2) = (key_hash1(&key), key_hash2(&key));
            match claim(&mut key) {
                ClaimReply::FirstWin => {
                    first += 1;
                    xor ^= h1;
                    sum = sum.wrapping_add(h2);
                }
                ClaimReply::Repeat => rep += 1,
                ClaimReply::Refused => panic!("reset refused"),
            }
        }
        let (mut w2_first, mut w2_rep) = (0, 0);
        for key in &mut second {
            match claim(key) {
                ClaimReply::FirstWin => w2_first += 1,
                ClaimReply::Repeat => w2_rep += 1,
                ClaimReply::Refused => panic!("reset refused"),
            }
        }
        eprintln!("RESET_CALLER id={c} ep1_first={} ep2_first={first} ep2_rep={rep} ep2_xor={xor} ep2_sum={sum} ep2_wave2_first={w2_first} ep2_wave2_rep={w2_rep}", stats.first_wins);
    }
    stats
}

fn run(cfg: &Config, origin: Instant) -> (Vec<CallerStats>, Service) {
    let phase = &Barrier::new(cfg.callers + 1);
    let progress = &Barrier::new(cfg.callers);
    let table = match cfg.arm.as_str() {
        "atomic" => {
            assert!(!cfg.dedicated_owner);
            Some(AtomicClaimTable::new(
                cfg.max_keys,
                cfg.refuse_at,
                cfg.callers,
            ))
        }
        "owner" => None,
        _ => process::exit(2),
    };
    thread::scope(|scope| {
        let mut handles = Vec::new();
        let (tx, rx) = mpsc::sync_channel(256);
        let mut replies = Vec::new();
        for c in 0..cfg.callers {
            handles.push(if let Some(table) = table.as_ref() {
                scope.spawn(move || {
                    run_caller(c, cfg, origin, phase, progress, |key| table.claim(c, key))
                })
            } else {
                let (reply_tx, reply_rx) = mpsc::sync_channel(2);
                replies.push(reply_tx);
                let tx = tx.clone();
                scope.spawn(move || {
                    let mut budget = POLL_ADAPT_INIT;
                    run_caller(c, cfg, origin, phase, progress, |key| {
                        tx.send(OwnerMsg::Claim {
                            caller: c,
                            key: std::mem::take(key),
                        })
                        .unwrap();
                        recv_with_policy(&reply_rx, cfg.caller_policy, &mut budget).unwrap()
                    })
                })
            });
        }
        let owner = table
            .is_none()
            .then(|| scope.spawn(move || serve(cfg, rx, replies)));
        let reset = || {
            phase.wait();
            let result = if let Some(table) = &table {
                let rotations = table.rotations();
                table.reset();
                Service {
                    rotations,
                    ..Default::default()
                }
            } else {
                let (ack, done) = mpsc::sync_channel(1);
                tx.send(OwnerMsg::Reset(ack)).unwrap();
                done.recv().unwrap()
            };
            phase.wait();
            result
        };
        let warm = reset();
        if owner.is_some() {
            assert_eq!(warm.requests, (cfg.callers * cfg.warmup) as u64);
            assert_eq!(warm.replies, warm.requests);
        }
        let timed = (cfg.mode == "reset").then(reset);
        let stats: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
        let last = if let Some(owner) = owner {
            tx.send(OwnerMsg::Stop).unwrap();
            let last = owner.join().unwrap();
            if let Some(epoch) = &timed {
                assert_eq!(last.requests, (2 * cfg.callers * cfg.ops) as u64);
                assert_eq!(last.replies, last.requests);
                assert_eq!(last.wins, epoch.wins);
                assert_eq!(last.repeats, epoch.repeats + epoch.requests);
            }
            last
        } else {
            Service {
                rotations: table.as_ref().unwrap().rotations(),
                ..Default::default()
            }
        };
        (stats, timed.unwrap_or(last))
    })
}

fn main() {
    let cfg = parse_args();
    let origin = Instant::now();
    assert!(cfg.ops > 0 && cfg.callers > 0 && cfg.max_keys > 0);
    let (stats, service) = run(&cfg, origin);
    let rotations = service.rotations;
    let min_start = stats
        .iter()
        .map(|s| s.samples.first().unwrap().start_ns)
        .min()
        .unwrap_or(0);
    let max_start = stats
        .iter()
        .map(|s| s.samples.first().unwrap().start_ns)
        .max()
        .unwrap_or(0);
    let min_end = stats
        .iter()
        .map(|s| s.samples.last().unwrap().end_ns)
        .min()
        .unwrap_or(0);
    let max_end = stats
        .iter()
        .map(|s| s.samples.last().unwrap().end_ns)
        .max()
        .unwrap_or(0);
    let span_ns = max_end.saturating_sub(min_start);
    let overlap_ok = if max_start < min_end { 1 } else { 0 };
    let overlap_ns = min_end.saturating_sub(max_start);

    let first_wins: u64 = stats.iter().map(|s| s.first_wins).sum();
    let repeats: u64 = stats.iter().map(|s| s.repeats).sum();
    let refused: u64 = stats.iter().map(|s| s.refused).sum();
    let errors = 0;
    let total_ops = first_wins + repeats + refused + errors;
    let win_xor = stats.iter().fold(0u64, |acc, s| acc ^ s.win_xor);
    let win_sum = stats
        .iter()
        .fold(0u64, |acc, s| acc.wrapping_add(s.win_sum));

    let mut first_all = Vec::with_capacity(first_wins as usize);
    let mut repeat_all = Vec::with_capacity(repeats as usize);
    let mut common_replies = 0;
    let mut common_wins = 0;
    for (id, s) in stats.iter().enumerate() {
        let mut inside = 0;
        let mut wins = 0;
        for sample in &s.samples {
            if sample.end_ns >= max_start && sample.end_ns <= min_end {
                inside += 1;
                wins += u64::from(sample.won);
            }
        }
        common_replies += inside;
        common_wins += wins;
        eprintln!("CALLER id={id} start={} finish={} replies={} wins={} common_replies={inside} common_wins={wins}", s.samples[0].start_ns, s.samples.last().unwrap().end_ns, s.samples.len(), s.first_wins);
        first_all.extend_from_slice(&s.first_lat_ns);
        repeat_all.extend_from_slice(&s.repeat_lat_ns);
    }
    first_all.sort_unstable();
    repeat_all.sort_unstable();

    let first_p50 = percentile(&first_all, 50, 100);
    let first_p95 = percentile(&first_all, 95, 100);
    let first_p99 = percentile(&first_all, 99, 100);
    let first_p999 = percentile(&first_all, 999, 1000);
    let first_max = *first_all.last().unwrap_or(&0);

    let repeat_p50 = percentile(&repeat_all, 50, 100);
    let repeat_p95 = percentile(&repeat_all, 95, 100);
    let repeat_p99 = percentile(&repeat_all, 99, 100);
    let repeat_p999 = percentile(&repeat_all, 999, 1000);
    let repeat_max = *repeat_all.last().unwrap_or(&0);

    let owners = if cfg.arm == "atomic" { 0 } else { 1 };
    println!(
        "RESULT arm=rust-{} path={} service_requests={} service_replies={} service_wins={} service_repeats={} service_refused={} common_replies={common_replies} common_wins={common_wins} mode={} callers={} ops={} warmup={} seed={} max_keys={} refuse_at={} rotations={} shards=1 owners={} dedicated={} owner_policy={} caller_policy={} total_ops={} first_wins={} repeats={} refused={} errors={} win_xor={} win_sum={} min_start_ns={} max_start_ns={} min_end_ns={} max_end_ns={} span_ns={} overlap_ok={} overlap_ns={} first_p50_ns={} first_p95_ns={} first_p99_ns={} first_p999_ns={} first_max_ns={} repeat_p50_ns={} repeat_p95_ns={} repeat_p99_ns={} repeat_p999_ns={} repeat_max_ns={}",
        cfg.arm,
        if owners == 0 { "direct" } else { "owner" },
        service.requests, service.replies, service.wins, service.repeats, service.refused,
        cfg.mode,
        cfg.callers,
        cfg.ops,
        cfg.warmup,
        cfg.seed,
        cfg.max_keys,
        cfg.refuse_at,
        rotations,
        owners,
        if cfg.dedicated_owner { 1 } else { 0 },
        cfg.owner_policy.as_str(),
        cfg.caller_policy.as_str(),
        total_ops,
        first_wins,
        repeats,
        refused,
        errors,
        win_xor,
        win_sum,
        min_start,
        max_start,
        min_end,
        max_end,
        span_ns,
        overlap_ok,
        overlap_ns,
        first_p50,
        first_p95,
        first_p99,
        first_p999,
        first_max,
        repeat_p50,
        repeat_p95,
        repeat_p99,
        repeat_p999,
        repeat_max,
    );
}
