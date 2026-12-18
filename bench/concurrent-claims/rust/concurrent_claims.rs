mod workload;

use std::cell::UnsafeCell;
use std::collections::HashSet;
use std::hint;
use std::process;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, SyncSender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;

use workload::{
    generate_mixed_keys, generate_mode_keys, key_hash1, key_hash2, make_skew_pool, mix64,
    parse_args, percentile, pin_current_thread, recv_with_policy, shard_hash, skew_wave_indices,
    CallerStats, ClaimReply, Config, FutexGate, MultiWaveBarrier, POLL_ADAPT_INIT, MAX_KEY_LEN,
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

enum OwnerMsg {
    Claim { caller: usize, key: Vec<u8> },
    Reset(SyncSender<()>),
    Stop(SyncSender<u64>),
}

fn run_atomic(cfg: &Config, origin: Instant, epoch_salt: u64) -> (Vec<CallerStats>, u64) {
    let table = Arc::new(AtomicClaimTable::new(cfg.max_keys, cfg.refuse_at, cfg.callers));
    let warm_arrived = Arc::new(AtomicUsize::new(0));
    let gate_warm = Arc::new(FutexGate::new());
    let gate_go = Arc::new(FutexGate::new());
    let ep2_arrived = Arc::new(AtomicUsize::new(0));
    let gate_ep2_ready = Arc::new(FutexGate::new());
    let gate_ep2_go = Arc::new(FutexGate::new());
    let skew_barrier = Arc::new(MultiWaveBarrier::new(cfg.callers, 8));
    let warm_salt = mix64(cfg.seed ^ 0x1111111111111111);
    let reset_phase = cfg.mode == "reset";
    let skew_phase = cfg.mode == "skew";
    let skew_pool = if skew_phase {
        Arc::new(make_skew_pool(cfg.max_keys * 3, epoch_salt))
    } else {
        Arc::new(Vec::new())
    };

    let mut handles = Vec::with_capacity(cfg.callers);
    for c in 0..cfg.callers {
        let table = Arc::clone(&table);
        let warm_arrived = Arc::clone(&warm_arrived);
        let gate_warm = Arc::clone(&gate_warm);
        let gate_go = Arc::clone(&gate_go);
        let ep2_arrived = Arc::clone(&ep2_arrived);
        let gate_ep2_ready = Arc::clone(&gate_ep2_ready);
        let gate_ep2_go = Arc::clone(&gate_ep2_go);
        let skew_barrier = Arc::clone(&skew_barrier);
        let skew_pool = Arc::clone(&skew_pool);
        let mode = cfg.mode.clone();
        let callers = cfg.callers;
        let ops = cfg.ops;
        let warmup = cfg.warmup;
        let seed = cfg.seed;
        let w = cfg.max_keys;
        handles.push(thread::spawn(move || {
            let warm_keys = generate_mixed_keys(c as u64, callers as u64, warmup, seed, warm_salt);
            let timed_keys =
                generate_mode_keys(&mode, c as u64, callers as u64, ops, seed, epoch_salt);
            let mut first_lat_ns = Vec::with_capacity(ops);
            let mut repeat_lat_ns = Vec::with_capacity(ops);
            for k in &warm_keys {
                let _ = table.claim(c, k);
            }
            if warm_arrived.fetch_add(1, Ordering::AcqRel) + 1 == callers {
                gate_warm.open(1);
            }
            gate_go.wait_for(1);

            let mut first_wins = 0u64;
            let mut repeats = 0u64;
            let mut refused = 0u64;
            let mut win_xor = 0u64;
            let mut win_sum = 0u64;

            let first_start_ns = origin.elapsed().as_nanos() as u64;
            if skew_phase {
                for wave in 0..7 {
                    let idxs = skew_wave_indices(wave, w, c);
                    let mut wf = 0u64;
                    let mut wr = 0u64;
                    let mut wref = 0u64;
                    let mut wxor = 0u64;
                    let mut wsum = 0u64;
                    for &idx in &idxs {
                        let k = &skew_pool[idx];
                        let t0 = Instant::now();
                        let rep = table.claim(c, k);
                        let dt = t0.elapsed().as_nanos() as u64;
                        match rep {
                            ClaimReply::FirstWin => {
                                wf += 1;
                                first_wins += 1;
                                let h1 = key_hash1(k);
                                let h2 = key_hash2(k);
                                wxor ^= h1;
                                wsum = wsum.wrapping_add(h2);
                                win_xor ^= h1;
                                win_sum = win_sum.wrapping_add(h2);
                                first_lat_ns.push(dt);
                            }
                            ClaimReply::Repeat => {
                                wr += 1;
                                repeats += 1;
                                repeat_lat_ns.push(dt);
                            }
                            ClaimReply::Refused => {
                                wref += 1;
                                refused += 1;
                            }
                        }
                    }
                    eprintln!(
                        "SKEW_CALLER id={} wave={} first={} rep={} ref={} xor={} sum={}",
                        c, wave, wf, wr, wref, wxor, wsum
                    );
                    skew_barrier.wait(wave);
                }
            } else {
                for k in &timed_keys {
                    let t0 = Instant::now();
                    let rep = table.claim(c, k);
                    let dt = t0.elapsed().as_nanos() as u64;
                    match rep {
                        ClaimReply::FirstWin => {
                            first_wins += 1;
                            win_xor ^= key_hash1(k);
                            win_sum = win_sum.wrapping_add(key_hash2(k));
                            first_lat_ns.push(dt);
                        }
                        ClaimReply::Repeat => {
                            repeats += 1;
                            repeat_lat_ns.push(dt);
                        }
                        ClaimReply::Refused => refused += 1,
                    }
                }
            }
            let finish_ns = origin.elapsed().as_nanos() as u64;

            if reset_phase {
                if ep2_arrived.fetch_add(1, Ordering::AcqRel) + 1 == callers {
                    gate_ep2_ready.open(1);
                }
                gate_ep2_go.wait_for(1);
                let mut ep2_first = 0u64;
                let mut ep2_rep = 0u64;
                let mut ep2_xor = 0u64;
                let mut ep2_sum = 0u64;
                for k in &timed_keys {
                    match table.claim(c, k) {
                        ClaimReply::FirstWin => {
                            ep2_first += 1;
                            ep2_xor ^= key_hash1(k);
                            ep2_sum = ep2_sum.wrapping_add(key_hash2(k));
                        }
                        ClaimReply::Repeat => ep2_rep += 1,
                        ClaimReply::Refused => refused += 1,
                    }
                }
                let mut ep2_second_first = 0u64;
                let mut ep2_second_rep = 0u64;
                for k in &timed_keys {
                    match table.claim(c, k) {
                        ClaimReply::FirstWin => ep2_second_first += 1,
                        ClaimReply::Repeat => ep2_second_rep += 1,
                        ClaimReply::Refused => refused += 1,
                    }
                }
                eprintln!(
                    "RESET_CALLER id={} ep1_first={} ep2_first={} ep2_rep={} ep2_xor={} ep2_sum={} ep2_wave2_first={} ep2_wave2_rep={}",
                    c, first_wins, ep2_first, ep2_rep, ep2_xor, ep2_sum, ep2_second_first, ep2_second_rep
                );
            }

            CallerStats {
                first_start_ns,
                finish_ns,
                first_wins,
                repeats,
                refused,
                errors: 0,
                win_xor,
                win_sum,
                first_lat_ns,
                repeat_lat_ns,
            }
        }));
    }

    gate_warm.wait_for(1);
    table.reset();
    gate_go.open(1);
    if reset_phase {
        gate_ep2_ready.wait_for(1);
        table.reset();
        gate_ep2_go.open(1);
    }

    let stats: Vec<CallerStats> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    let rots = table.rotations();
    (stats, rots)
}

fn run_owner(cfg: &Config, origin: Instant, epoch_salt: u64) -> (Vec<CallerStats>, u64) {
    let mut reply_txs = Vec::with_capacity(cfg.callers);
    let mut reply_rxs = Vec::with_capacity(cfg.callers);
    for _ in 0..cfg.callers {
        let (tx, rx) = mpsc::sync_channel::<ClaimReply>(2);
        reply_txs.push(tx);
        reply_rxs.push(Some(rx));
    }

    let (owner_tx, owner_rx) = mpsc::sync_channel::<OwnerMsg>(256);
    let replies = reply_txs.clone();
    let owner_policy = cfg.owner_policy;
    let dedicated = cfg.dedicated_owner;
    let owner_cpu = cfg.owner_cpu;
    let max_keys = cfg.max_keys;
    let refuse_at = cfg.refuse_at;
    let owner_handle = thread::spawn(move || {
        if dedicated {
            pin_current_thread(&[owner_cpu]);
        }
        let mut current: HashSet<Vec<u8>> = HashSet::with_capacity(max_keys.min(262144));
        let mut previous: HashSet<Vec<u8>> = HashSet::new();
        let mut admitted: usize = 0;
        let mut rotations: u64 = 0;
        let mut budget = POLL_ADAPT_INIT;
        while let Some(msg) = recv_with_policy(&owner_rx, owner_policy, &mut budget) {
            match msg {
                OwnerMsg::Claim { caller, key } => {
                    let reply = if current.contains(&key)
                        || (!previous.is_empty() && previous.contains(&key))
                    {
                        ClaimReply::Repeat
                    } else if refuse_at > 0 && admitted >= refuse_at {
                        ClaimReply::Refused
                    } else {
                        if current.len() >= max_keys {
                            previous = std::mem::take(&mut current);
                            rotations += 1;
                        }
                        current.insert(key);
                        admitted += 1;
                        ClaimReply::FirstWin
                    };
                    let _ = replies[caller].send(reply);
                }
                OwnerMsg::Reset(ack) => {
                    current.clear();
                    previous.clear();
                    admitted = 0;
                    rotations = 0;
                    let _ = ack.send(());
                }
                OwnerMsg::Stop(ack) => {
                    let _ = ack.send(rotations);
                    break;
                }
            }
        }
    });

    let warm_arrived = Arc::new(AtomicUsize::new(0));
    let gate_warm = Arc::new(FutexGate::new());
    let gate_go = Arc::new(FutexGate::new());
    let ep2_arrived = Arc::new(AtomicUsize::new(0));
    let gate_ep2_ready = Arc::new(FutexGate::new());
    let gate_ep2_go = Arc::new(FutexGate::new());
    let skew_barrier = Arc::new(MultiWaveBarrier::new(cfg.callers, 8));
    let warm_salt = mix64(cfg.seed ^ 0x1111111111111111);
    let reset_phase = cfg.mode == "reset";
    let skew_phase = cfg.mode == "skew";
    let skew_pool = if skew_phase {
        Arc::new(make_skew_pool(cfg.max_keys * 3, epoch_salt))
    } else {
        Arc::new(Vec::new())
    };

    let mut handles = Vec::with_capacity(cfg.callers);
    for c in 0..cfg.callers {
        let tx = owner_tx.clone();
        let rx = reply_rxs[c].take().unwrap();
        let warm_arrived = Arc::clone(&warm_arrived);
        let gate_warm = Arc::clone(&gate_warm);
        let gate_go = Arc::clone(&gate_go);
        let ep2_arrived = Arc::clone(&ep2_arrived);
        let gate_ep2_ready = Arc::clone(&gate_ep2_ready);
        let gate_ep2_go = Arc::clone(&gate_ep2_go);
        let skew_barrier = Arc::clone(&skew_barrier);
        let skew_pool = Arc::clone(&skew_pool);
        let mode = cfg.mode.clone();
        let callers = cfg.callers;
        let ops = cfg.ops;
        let warmup = cfg.warmup;
        let seed = cfg.seed;
        let w = cfg.max_keys;
        let caller_policy = cfg.caller_policy;
        let dedicated = cfg.dedicated_owner;
        let caller_cpus = cfg.caller_cpus.clone();
        handles.push(thread::spawn(move || {
            if dedicated {
                pin_current_thread(&caller_cpus);
            }
            let warm_keys = generate_mixed_keys(c as u64, callers as u64, warmup, seed, warm_salt);
            let timed_keys =
                generate_mode_keys(&mode, c as u64, callers as u64, ops, seed, epoch_salt);
            let mut first_lat_ns = Vec::with_capacity(ops);
            let mut repeat_lat_ns = Vec::with_capacity(ops);
            let mut budget = POLL_ADAPT_INIT;
            for k in warm_keys {
                tx.send(OwnerMsg::Claim { caller: c, key: k }).unwrap();
                let _ = recv_with_policy(&rx, caller_policy, &mut budget).unwrap();
            }
            if warm_arrived.fetch_add(1, Ordering::AcqRel) + 1 == callers {
                gate_warm.open(1);
            }
            gate_go.wait_for(1);

            let mut first_wins = 0u64;
            let mut repeats = 0u64;
            let mut refused = 0u64;
            let mut errors = 0u64;
            let mut win_xor = 0u64;
            let mut win_sum = 0u64;

            let mut timed_keys_opt = if reset_phase || skew_phase {
                None
            } else {
                Some(timed_keys)
            };
            let saved_keys = if reset_phase {
                generate_mode_keys(&mode, c as u64, callers as u64, ops, seed, epoch_salt)
            } else {
                Vec::new()
            };

            let first_start_ns = origin.elapsed().as_nanos() as u64;
            if skew_phase {
                for wave in 0..7 {
                    let idxs = skew_wave_indices(wave, w, c);
                    let mut wf = 0u64;
                    let mut wr = 0u64;
                    let mut wref = 0u64;
                    let mut wxor = 0u64;
                    let mut wsum = 0u64;
                    for &idx in &idxs {
                        let k = &skew_pool[idx];
                        let h1 = key_hash1(k);
                        let h2 = key_hash2(k);
                        let t0 = Instant::now();
                        if tx
                            .send(OwnerMsg::Claim {
                                caller: c,
                                key: k.clone(),
                            })
                            .is_err()
                        {
                            errors += 1;
                            continue;
                        }
                        let rep = match recv_with_policy(&rx, caller_policy, &mut budget) {
                            Some(r) => r,
                            None => {
                                errors += 1;
                                continue;
                            }
                        };
                        let dt = t0.elapsed().as_nanos() as u64;
                        match rep {
                            ClaimReply::FirstWin => {
                                wf += 1;
                                first_wins += 1;
                                wxor ^= h1;
                                wsum = wsum.wrapping_add(h2);
                                win_xor ^= h1;
                                win_sum = win_sum.wrapping_add(h2);
                                first_lat_ns.push(dt);
                            }
                            ClaimReply::Repeat => {
                                wr += 1;
                                repeats += 1;
                                repeat_lat_ns.push(dt);
                            }
                            ClaimReply::Refused => {
                                wref += 1;
                                refused += 1;
                            }
                        }
                    }
                    eprintln!(
                        "SKEW_CALLER id={} wave={} first={} rep={} ref={} xor={} sum={}",
                        c, wave, wf, wr, wref, wxor, wsum
                    );
                    skew_barrier.wait(wave);
                }
            } else if let Some(owned_keys) = timed_keys_opt.take() {
                for k in owned_keys {
                    let h1 = key_hash1(&k);
                    let h2 = key_hash2(&k);
                    let t0 = Instant::now();
                    if tx.send(OwnerMsg::Claim { caller: c, key: k }).is_err() {
                        errors += 1;
                        continue;
                    }
                    let rep = match recv_with_policy(&rx, caller_policy, &mut budget) {
                        Some(r) => r,
                        None => {
                            errors += 1;
                            continue;
                        }
                    };
                    let dt = t0.elapsed().as_nanos() as u64;
                    match rep {
                        ClaimReply::FirstWin => {
                            first_wins += 1;
                            win_xor ^= h1;
                            win_sum = win_sum.wrapping_add(h2);
                            first_lat_ns.push(dt);
                        }
                        ClaimReply::Repeat => {
                            repeats += 1;
                            repeat_lat_ns.push(dt);
                        }
                        ClaimReply::Refused => refused += 1,
                    }
                }
            } else {
                for k in &saved_keys {
                    let h1 = key_hash1(k);
                    let h2 = key_hash2(k);
                    let t0 = Instant::now();
                    if tx
                        .send(OwnerMsg::Claim {
                            caller: c,
                            key: k.clone(),
                        })
                        .is_err()
                    {
                        errors += 1;
                        continue;
                    }
                    let rep = match recv_with_policy(&rx, caller_policy, &mut budget) {
                        Some(r) => r,
                        None => {
                            errors += 1;
                            continue;
                        }
                    };
                    let dt = t0.elapsed().as_nanos() as u64;
                    match rep {
                        ClaimReply::FirstWin => {
                            first_wins += 1;
                            win_xor ^= h1;
                            win_sum = win_sum.wrapping_add(h2);
                            first_lat_ns.push(dt);
                        }
                        ClaimReply::Repeat => {
                            repeats += 1;
                            repeat_lat_ns.push(dt);
                        }
                        ClaimReply::Refused => refused += 1,
                    }
                }
            }
            let finish_ns = origin.elapsed().as_nanos() as u64;

            if reset_phase {
                if ep2_arrived.fetch_add(1, Ordering::AcqRel) + 1 == callers {
                    gate_ep2_ready.open(1);
                }
                gate_ep2_go.wait_for(1);
                let mut ep2_first = 0u64;
                let mut ep2_rep = 0u64;
                let mut ep2_xor = 0u64;
                let mut ep2_sum = 0u64;
                for k in &saved_keys {
                    let h1 = key_hash1(k);
                    let h2 = key_hash2(k);
                    tx.send(OwnerMsg::Claim {
                        caller: c,
                        key: k.clone(),
                    })
                    .unwrap();
                    match recv_with_policy(&rx, caller_policy, &mut budget).unwrap() {
                        ClaimReply::FirstWin => {
                            ep2_first += 1;
                            ep2_xor ^= h1;
                            ep2_sum = ep2_sum.wrapping_add(h2);
                        }
                        ClaimReply::Repeat => ep2_rep += 1,
                        ClaimReply::Refused => refused += 1,
                    }
                }
                let mut ep2_second_first = 0u64;
                let mut ep2_second_rep = 0u64;
                for k in &saved_keys {
                    tx.send(OwnerMsg::Claim {
                        caller: c,
                        key: k.clone(),
                    })
                    .unwrap();
                    match recv_with_policy(&rx, caller_policy, &mut budget).unwrap() {
                        ClaimReply::FirstWin => ep2_second_first += 1,
                        ClaimReply::Repeat => ep2_second_rep += 1,
                        ClaimReply::Refused => refused += 1,
                    }
                }
                eprintln!(
                    "RESET_CALLER id={} ep1_first={} ep2_first={} ep2_rep={} ep2_xor={} ep2_sum={} ep2_wave2_first={} ep2_wave2_rep={}",
                    c, first_wins, ep2_first, ep2_rep, ep2_xor, ep2_sum, ep2_second_first, ep2_second_rep
                );
            }

            CallerStats {
                first_start_ns,
                finish_ns,
                first_wins,
                repeats,
                refused,
                errors,
                win_xor,
                win_sum,
                first_lat_ns,
                repeat_lat_ns,
            }
        }));
    }

    gate_warm.wait_for(1);
    {
        let (ack_tx, ack_rx) = mpsc::sync_channel::<()>(1);
        owner_tx.send(OwnerMsg::Reset(ack_tx)).unwrap();
        ack_rx.recv().unwrap();
    }
    gate_go.open(1);

    if reset_phase {
        gate_ep2_ready.wait_for(1);
        let (ack_tx, ack_rx) = mpsc::sync_channel::<()>(1);
        owner_tx.send(OwnerMsg::Reset(ack_tx)).unwrap();
        ack_rx.recv().unwrap();
        gate_ep2_go.open(1);
    }

    let stats: Vec<CallerStats> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    let (stop_tx, stop_rx) = mpsc::sync_channel::<u64>(1);
    let _ = owner_tx.send(OwnerMsg::Stop(stop_tx));
    let rots = stop_rx.recv().unwrap_or(0);
    owner_handle.join().unwrap();
    (stats, rots)
}

fn main() {
    let cfg = parse_args();
    let origin = Instant::now();
    let epoch_salt = mix64(cfg.seed ^ 0x2222222222222222);

    let (stats, rotations) = match cfg.arm.as_str() {
        "atomic" => run_atomic(&cfg, origin, epoch_salt),
        "owner" => run_owner(&cfg, origin, epoch_salt),
        _ => {
            eprintln!("unknown arm: {}", cfg.arm);
            process::exit(2);
        }
    };

    let min_start = stats.iter().map(|s| s.first_start_ns).min().unwrap_or(0);
    let max_start = stats.iter().map(|s| s.first_start_ns).max().unwrap_or(0);
    let min_end = stats.iter().map(|s| s.finish_ns).min().unwrap_or(0);
    let max_end = stats.iter().map(|s| s.finish_ns).max().unwrap_or(0);
    let span_ns = max_end.saturating_sub(min_start);
    let overlap_ok = if max_start < min_end { 1 } else { 0 };
    let overlap_ns = min_end.saturating_sub(max_start);

    let first_wins: u64 = stats.iter().map(|s| s.first_wins).sum();
    let repeats: u64 = stats.iter().map(|s| s.repeats).sum();
    let refused: u64 = stats.iter().map(|s| s.refused).sum();
    let errors: u64 = stats.iter().map(|s| s.errors).sum();
    let total_ops = first_wins + repeats + refused + errors;
    let win_xor = stats.iter().fold(0u64, |acc, s| acc ^ s.win_xor);
    let win_sum = stats
        .iter()
        .fold(0u64, |acc, s| acc.wrapping_add(s.win_sum));

    let mut first_all = Vec::with_capacity(first_wins as usize);
    let mut repeat_all = Vec::with_capacity(repeats as usize);
    for s in &stats {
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
        "RESULT arm=rust-{} mode={} callers={} ops={} warmup={} seed={} max_keys={} refuse_at={} rotations={} shards=1 owners={} dedicated={} owner_policy={} caller_policy={} total_ops={} first_wins={} repeats={} refused={} errors={} win_xor={} win_sum={} min_start_ns={} max_start_ns={} min_end_ns={} max_end_ns={} span_ns={} overlap_ok={} overlap_ns={} first_p50_ns={} first_p95_ns={} first_p99_ns={} first_p999_ns={} first_max_ns={} repeat_p50_ns={} repeat_p95_ns={} repeat_p99_ns={} repeat_p999_ns={} repeat_max_ns={}",
        cfg.arm,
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
