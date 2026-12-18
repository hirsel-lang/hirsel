//! Fixed storage per writer. Producers never wait for the snapshot reader.
//! It releases every producer slot before touching the output.
use super::{
    coverage::{category, end, write_words},
    *,
};
use hirsel_observation_format::{Edge, Entity, Stage};
use std::path::Path;
use std::sync::atomic::Ordering::SeqCst;

mod cpu;
use cpu::Cpu;

const STACK: usize = 256 * 1024;
const RESERVE: usize = STACK + 64 * 1024;
const OPEN: usize = 8;
const WINDOW_BYTES: usize = HEADER_BYTES + 5 * 8;

const FIXED_WIRE: usize = 4096;

#[derive(Clone, Copy)]
struct Event {
    ts: u64,
    kind: Kind,
    len: usize,
    words: [u64; 7],
}

#[derive(Default)]
struct History {
    events: Vec<Event>,
    next: usize,
    gaps: Gaps,
}

impl History {
    fn push(&mut self, ts: u64, kind: Kind, words: &[u64], bytes: &[u8]) {
        if words.len() > 7 || !bytes.is_empty() {
            self.gaps.add(kind, GapCause::Omitted, ts);
            return;
        }
        let mut event = Event {
            ts,
            kind,
            len: words.len(),
            words: [0; 7],
        };
        event.words[..words.len()].copy_from_slice(words);
        if self.events.len() == self.events.capacity() {
            let old = std::mem::replace(&mut self.events[self.next], event);
            self.gaps.add(old.kind, GapCause::Evicted, old.ts);
            self.next = (self.next + 1) % self.events.capacity();
        } else {
            self.events.push(event);
        }
    }
}

#[derive(Default)]
struct Misses {
    windows: [[AtomicU64; 3]; 8],
}

impl Misses {
    fn lost(&self, kind: Kind, ts: u64) {
        let [count, first, last] = &self.windows[category(kind)];
        first.fetch_max(!ts, SeqCst);
        last.fetch_max(ts, SeqCst);
        count.fetch_add(1, SeqCst);
    }

    fn collect(&self, gaps: &mut Gaps, reset: bool) {
        for (window, [n, first, last]) in gaps.windows[0].iter_mut().zip(&self.windows) {
            let read = |x: &AtomicU64| {
                if reset {
                    x.swap(0, SeqCst)
                } else {
                    x.load(SeqCst)
                }
            };
            let count = read(n);
            if count != 0 {
                merge(window, [count, !read(first), read(last)]);
            }
        }
    }
}

fn merge([n, lo, hi]: &mut [u64; 3], [count, first, last]: [u64; 3]) {
    if count != 0 {
        *lo = if *n == 0 { first } else { (*lo).min(first) };
        *hi = (*hi).max(last);
        *n += count;
    }
}

struct Slot {
    history: Mutex<History>,
    missed: Misses,
}

#[derive(Clone, Copy)]
struct Life {
    tid: u32,
    sequence: u64,
    retired: bool,
}

#[derive(Default)]
struct Registry {
    lives: Vec<Life>,
    registered: u64,
    pooled: u64,
    pooled_active: u64,
    cutting: bool,
    prior: Gaps,
}

#[derive(Clone, Copy)]
struct Request {
    id: u64,
    start: u64,
}

#[derive(Default)]
struct Watch {
    generation: AtomicU64,
    id: AtomicU64,
    start: AtomicU64,
}

pub(super) struct Recorder {
    slots: Vec<Slot>,
    registry: Mutex<Registry>,
    overflow: Misses,
    open: Vec<Watch>,
    generation: AtomicU64,
    uncertain: AtomicU64,
    threshold: Option<u64>,
    budget: usize,
    charged: usize,
}

pub(super) struct Handle {
    recorder: Arc<Recorder>,
    slot: Option<usize>,
}

impl Handle {
    pub(super) fn append(&self, kind: Kind, words: &[u64], bytes: &[u8]) {
        let now = now_ns();
        let recorder = &self.recorder;
        if kind == Kind::Mark && recorder.threshold.is_some() {
            recorder.track(now, words);
        }
        let Some(index) = self.slot else {
            return recorder.overflow.lost(kind, now);
        };
        let slot = &recorder.slots[index];
        match slot.history.try_lock() {
            Ok(mut history) => history.push(now, kind, words, bytes),
            Err(_) => slot.missed.lost(kind, now),
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        let mut registry = self
            .recorder
            .registry
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(index) = self.slot {
            registry.lives[index].retired = true;
        } else {
            registry.pooled_active -= 1;
        }
    }
}

fn reserved<T>(count: usize) -> io::Result<Vec<T>> {
    let mut v = Vec::new();
    v.try_reserve_exact(count).map_err(io::Error::other)?;
    Ok(v)
}

impl Recorder {
    fn new(
        total: usize,
        threshold: Option<u64>,
        cpu_bytes: usize,
    ) -> io::Result<(Arc<Self>, Vec<u8>, Vec<Life>)> {
        let budget = total - cpu_bytes;
        if !(1 << 20..=isize::MAX as usize).contains(&budget) || threshold == Some(0) {
            return Err(io::Error::other(
                "rolling capture requires at least 1048576 bytes and a positive threshold",
            ));
        }
        let count = (budget / (1 << 19)).isqrt() * 8;
        let overhead = size_of::<Slot>()
            + 2 * size_of::<Life>()
            + OPEN * size_of::<Watch>()
            + WINDOW_BYTES * 25;
        let depth = ((budget - RESERVE - FIXED_WIRE) / count - overhead)
            / (size_of::<Event>() + HEADER_BYTES + 7 * 8);
        let wire_bytes = count * ((HEADER_BYTES + 7 * 8) * depth + WINDOW_BYTES * 25) + FIXED_WIRE;
        let cpu_wire = if cpu_bytes == 0 {
            0
        } else {
            Cpu::capacity(cpu_bytes)?.1
        };
        let wire_bytes = wire_bytes + cpu_wire;
        let mut wire = reserved(wire_bytes)?;
        wire.resize(wire_bytes, 0);
        let census = reserved(count)?;
        let mut slots = reserved(count)?;
        for _ in 0..count {
            slots.push(Slot {
                history: Mutex::new(History {
                    events: reserved(depth)?,
                    ..Default::default()
                }),
                missed: Default::default(),
            });
        }
        let lives = reserved(count)?;
        let mut open = reserved(OPEN * count)?;
        open.resize_with(OPEN * count, Watch::default);
        let charged = RESERVE
            + (cpu_bytes - cpu_wire)
            + wire.capacity()
            + size_of::<Slot>() * slots.capacity()
            + size_of::<Life>() * (lives.capacity() + census.capacity())
            + size_of::<Watch>() * open.capacity()
            + slots
                .iter()
                .map(|s| {
                    s.history
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .events
                        .capacity()
                        * size_of::<Event>()
                })
                .sum::<usize>();
        if charged > total {
            return Err(io::Error::other("rolling storage exceeds budget"));
        }
        Ok((
            Arc::new(Self {
                slots,
                registry: Mutex::new(Registry {
                    lives,
                    registered: u64::from(cpu_bytes != 0),
                    ..Default::default()
                }),
                overflow: Default::default(),
                open,
                generation: 1.into(),
                uncertain: 0.into(),
                threshold,
                budget: total,
                charged,
            }),
            wire,
            census,
        ))
    }

    pub(super) fn register(self: &Arc<Self>, tid: u32) -> Handle {
        let mut reg = self
            .registry
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let life = Life {
            tid,
            sequence: reg.registered,
            retired: false,
        };
        reg.registered += 1;
        let slot = if reg.lives.len() < self.slots.len() {
            reg.lives.push(life);
            Some(reg.lives.len() - 1)
        } else if !reg.cutting
            && let Some((index, _)) = reg
                .lives
                .iter()
                .enumerate()
                .filter(|(_, l)| l.retired)
                .min_by_key(|(_, l)| l.sequence)
        {
            let slot = &self.slots[index];
            let mut h = slot
                .history
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            for e in h.events.drain(..) {
                reg.prior.add(e.kind, GapCause::Evicted, e.ts);
            }
            h.next = 0;
            slot.missed.collect(&mut reg.prior, true);
            for (dst, src) in reg
                .prior
                .windows
                .iter_mut()
                .flatten()
                .zip(std::mem::take(&mut h.gaps).windows.into_iter().flatten())
            {
                merge(dst, src);
            }
            reg.pooled += 1;
            reg.lives[index] = life;
            Some(index)
        } else {
            reg.pooled += 1;
            reg.pooled_active += 1;
            None
        };
        Handle {
            recorder: self.clone(),
            slot,
        }
    }

    fn track(&self, now: u64, words: &[u64]) {
        let &[stage, edge, entity, id, ..] = words else {
            return;
        };
        if stage != Stage::Request as u64 || entity != Entity::Request as u64 {
            return;
        }
        if edge == Edge::Point as u64 {
            return;
        }
        for watch in &self.open {
            let generation = watch.generation.load(SeqCst);
            if generation != 0 && generation != u64::MAX && watch.id.load(SeqCst) == id {
                let _ = watch
                    .generation
                    .compare_exchange(generation, 0, SeqCst, SeqCst);
            }
        }
        if edge != Edge::Begin as u64 {
            return;
        }
        for watch in &self.open {
            if watch
                .generation
                .compare_exchange(0, u64::MAX, SeqCst, SeqCst)
                .is_ok()
            {
                watch.id.store(id, SeqCst);
                watch.start.store(now, SeqCst);
                watch
                    .generation
                    .store(self.generation.fetch_add(1, SeqCst), SeqCst);
                return;
            }
        }
        self.uncertain.fetch_add(1, SeqCst);
    }

    fn due(&self, now: u64) -> Option<Request> {
        let delay = self.threshold?;
        for watch in &self.open {
            let generation = watch.generation.load(SeqCst);
            if generation == 0 || generation == u64::MAX {
                continue;
            }
            let start = watch.start.load(SeqCst);
            let id = watch.id.load(SeqCst);
            if now.saturating_sub(start) >= delay
                && watch
                    .generation
                    .compare_exchange(generation, 0, SeqCst, SeqCst)
                    .is_ok()
            {
                return Some(Request { id, start });
            }
        }
        None
    }

    fn capture(
        &self,
        wire: &mut [u8],
        census: &mut Vec<Life>,
        trigger: u64,
        request: Option<Request>,
        at: u64,
        cpu: Option<&Cpu>,
    ) -> io::Result<usize> {
        let capacity = wire.len();
        let mut output = wire;
        let (registered, pooled, pooled_active, prior) = {
            let mut reg = self
                .registry
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            census.clear();
            census.extend_from_slice(&reg.lives);
            let mut prior = reg.prior;
            self.overflow.collect(&mut prior, false);
            reg.cutting = true;
            (reg.registered, reg.pooled, reg.pooled_active, prior)
        };
        let result = (|| {
            output.write_all(&MAGIC)?;
            write_words(
                &mut output,
                0,
                u64::MAX,
                at,
                Kind::Snapshot,
                &[
                    trigger,
                    request.map_or(0, |r| r.id),
                    request.map_or(0, |r| r.start),
                    self.threshold.unwrap_or(0),
                    self.budget as u64,
                    self.charged as u64,
                    pooled,
                    pooled_active,
                    self.uncertain.load(SeqCst),
                ],
            )?;
            for (slot, life) in self.slots.iter().zip(census.iter()) {
                let h = slot
                    .history
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                let mut gaps = h.gaps;
                slot.missed.collect(&mut gaps, false);
                let observed = now_ns();
                for e in h.events[h.next..].iter().chain(&h.events[..h.next]) {
                    write_words(
                        &mut output,
                        life.tid,
                        life.sequence,
                        e.ts,
                        e.kind,
                        &e.words[..e.len],
                    )?;
                }
                evidence(&mut output, *life, &gaps, h.events.len() as u64, observed)?;
            }
            if pooled != 0 {
                evidence(
                    &mut output,
                    Life {
                        tid: 0,
                        sequence: u64::MAX,
                        retired: pooled_active == 0,
                    },
                    &prior,
                    0,
                    now_ns(),
                )?;
            }
            if let Some(cpu) = cpu {
                cpu.write(&mut output, trigger == 3)?;
            }
            end(&mut output, registered, true, false)?;
            Ok(capacity - output.len())
        })();
        self.registry
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .cutting = false;
        result
    }
}

fn evidence(
    output: &mut impl Write,
    life: Life,
    gaps: &Gaps,
    retained: u64,
    ts: u64,
) -> io::Result<()> {
    let mut lost = 0;
    let mut evicted = 0;
    for (_, words) in gaps.records() {
        if words[0] == GapCause::Evicted as u64 {
            evicted += words[1];
        } else {
            lost += words[1];
        }
        write_words(output, life.tid, life.sequence, ts, Kind::Gap, &words)?;
    }
    write_words(
        output,
        life.tid,
        life.sequence,
        ts,
        Kind::Loss,
        &[
            lost,
            0,
            evicted,
            retained + lost + evicted,
            u64::from(life.retired),
        ],
    )
}

pub(super) fn start(
    path: &Path,
    budget: usize,
    threshold: Option<u64>,
    hz: Option<u64>,
) -> io::Result<Run> {
    let cpu_bytes = if hz.is_some() { budget / 2 } else { 0 };
    let (recorder, mut wire, mut census) = Recorder::new(budget, threshold, cpu_bytes)?;
    let mut cpu = hz.map(|hz| Cpu::new(cpu_bytes, hz)).transpose()?;
    let final_file = File::options().write(true).truncate(true).open(path)?;
    let idle = path.with_extension("idle");
    let automatic = path.with_extension("automatic");
    let request = path.with_extension("request");
    let ready = path.with_extension("ready");
    let failed = path.with_extension("failed");
    let pending = path.with_extension("pending");
    let shared = Arc::new(Shared {
        tasks: true,
        chunk_bytes: 0,
        burst_bytes: Arc::new(0.into()),
        live_memory: false,
        memory: false,
        new_threads: Mutex::default(),
        registered: 0.into(),
        done: false.into(),
        drain: crate::host::park::Parker::new(),
        rolling: Some(recorder.clone()),
    });
    let reader = shared.clone();
    let drain = thread::Builder::new()
        .name("hirsel-profile".into())
        .stack_size(STACK)
        .spawn(move || {
            let mut host = cpu.as_mut().and_then(|cpu| cpu.open());
            while !reader.done.load(Ordering::Acquire) {
                // A single pre-existing token moves between states. A failed
                // write can be acknowledged even if creating a file now fails.
                if let (Some(cpu), Some(host)) = (&mut cpu, &mut host) {
                    cpu.round(&mut **host);
                }
                let trigger = if request.try_exists()? {
                    Some((&request, None))
                } else if idle.try_exists()?
                    && let Some(due) = recorder.due(now_ns())
                {
                    match std::fs::rename(&idle, &automatic) {
                        Ok(()) => Some((&automatic, Some(due))),
                        Err(error) if error.kind() == io::ErrorKind::NotFound => {
                            eprintln!("hirsel: threshold coalesced with manual snapshot");
                            None
                        }
                        Err(error) => return Err(error),
                    }
                } else {
                    None
                };
                if let Some((claim, due)) = trigger {
                    let result = recorder
                        .capture(
                            &mut wire,
                            &mut census,
                            if due.is_some() { 2 } else { 1 },
                            due,
                            // A manual token can arrive between checking the clock
                            // and testing the path. Stamp only after claiming it.
                            now_ns(),
                            cpu.as_ref(),
                        )
                        .and_then(|length| {
                            let mut file = File::create_new(&pending)?;
                            file.write_all(&wire[..length])?;
                            file.sync_all()
                        });
                    if let Err(error) = result {
                        eprintln!("hirsel: rolling snapshot failed: {error}");
                        std::fs::rename(claim, &failed)?;
                    } else {
                        std::fs::rename(claim, &ready)?;
                    }
                }
                let mut deadline = now_ns().saturating_add(5_000_000);
                if host.is_some()
                    && let Some(cpu) = &cpu
                {
                    deadline = deadline.min(cpu.deadline());
                }
                reader.drain.park(Some(deadline));
            }
            let length =
                recorder.capture(&mut wire, &mut census, 3, None, now_ns(), cpu.as_ref())?;
            (&final_file).write_all(&wire[..length])
        })?;
    *RUN.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(shared.clone());
    crate::prof_units::start_units(true);
    Ok(Run {
        shared,
        drain: Some(drain),
        sampler: None,
    })
}

#[cfg(feature = "testing")]
pub mod harness {
    use super::*;
    pub struct Rolling {
        recorder: Arc<Recorder>,
        wire: Vec<u8>,
        census: Vec<Life>,
    }

    pub struct Worker(Handle);

    impl Worker {
        pub fn append(&self, kind: Kind, words: &[u64]) {
            self.0.append(kind, words, &[]);
        }
    }

    impl Rolling {
        pub fn new(budget: usize, threshold: Option<u64>) -> io::Result<Self> {
            let (recorder, wire, census) = Recorder::new(budget, threshold, 0)?;
            Ok(Self {
                recorder,
                wire,
                census,
            })
        }

        pub fn register(&self, tid: u32) -> Worker {
            Worker(self.recorder.register(tid))
        }

        pub fn snapshot(&mut self, output: &mut impl Write) -> io::Result<()> {
            let length =
                self.recorder
                    .capture(&mut self.wire, &mut self.census, 1, None, now_ns(), None)?;
            output.write_all(&self.wire[..length])
        }

        pub fn threshold_snapshot(&mut self, output: &mut impl Write) -> io::Result<()> {
            let at = now_ns();
            let due = self
                .recorder
                .due(at)
                .ok_or_else(|| io::Error::other("no open request due"))?;
            let length =
                self.recorder
                    .capture(&mut self.wire, &mut self.census, 2, Some(due), at, None)?;
            output.write_all(&self.wire[..length])
        }

        pub fn holding_first_slot<T>(&self, work: impl FnOnce() -> T) -> T {
            let _slot = self.recorder.slots[0]
                .history
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            work()
        }

        pub fn track(&self, now: u64, words: &[u64]) {
            self.recorder.track(now, words);
        }
        pub fn due(&self, now: u64) -> Option<(u64, u64)> {
            self.recorder.due(now).map(|r| (r.id, r.start))
        }
    }
}
