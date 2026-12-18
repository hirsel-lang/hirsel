//! Bounded per-thread chunks for passive runtime observation.
pub(crate) use hirsel_observation_format::Kind;
use hirsel_observation_format::{GapCause, HEADER_BYTES, MAGIC, RECORD_BYTES, payload_bytes};
use std::{
    cell::{Cell, RefCell},
    fs::File,
    io::{self, BufWriter, Write},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};
use {
    crate::prof_sampler::{Stack, sampler},
    crate::tasks::State,
};

mod chunks;
mod coverage;
mod output;
mod rolling;
use coverage::{Gaps, end, loss_footer, nested};

// Only the two base chunks allocate at registration. Extra slots are
// populated on demand, with a separate run-wide charge for their payload.
const BURST_SLOTS: usize = 32;
const DEFAULT_CHUNK_BYTES: usize = RECORD_BYTES;
const LIVE_MEMORY_CHUNK_BYTES: usize = 512 * 1024;

const MAX_CHUNK_BYTES: usize = 64 * 1024 * 1024;

thread_local! {
    static ROLLING: RefCell<Option<rolling::Handle>> = const { RefCell::new(None) };
    static WRITER: RefCell<Option<Writer>> = const { RefCell::new(None) };
    static TASKS: Cell<bool> = const { Cell::new(false) };
}

/// Make `writer` this thread's writer. The previous one retires after the
/// slot is released, so records it emits while retiring reach the new one.
fn install(writer: Option<Writer>) {
    TASKS.set(writer.as_ref().is_some_and(|writer| writer.tasks));
    drop(WRITER.replace(writer));
}
static RUN: Mutex<Option<Arc<Shared>>> = Mutex::new(None);

pub use chunks::Chunk;

pub struct Thread {
    pub chunks: [Chunk; 2],
    extra: [OnceLock<Chunk>; BURST_SLOTS],
    dead: AtomicBool,
    pub lost: AtomicU64,
    memory_emitted: AtomicU64,
    tid: u32,
    sequence: u64,
    attempts: AtomicU64,
    tail: OnceLock<Gaps>,
}

pub struct Writer {
    thread: Arc<Thread>,
    index: usize,
    added: usize,
    used: usize,
    capacity: usize,
    tasks: bool,
    lost: u64,
    memory_emitted: u64,
    gaps: Gaps,
    attempts: u64,
    /// The drain of a live run, woken as each chunk seals.
    drain: Option<Arc<Shared>>,
}

impl Writer {
    pub fn new(thread: Arc<Thread>, capacity: usize, tasks: bool) -> Self {
        Self {
            thread,
            index: 0,
            added: 0,
            used: 0,
            capacity,
            tasks,
            lost: 0,
            memory_emitted: 0,
            gaps: Gaps::default(),
            attempts: 0,
            drain: None,
        }
    }

    pub fn append(&mut self, kind: Kind, words: &[u64], bytes: &[u8]) {
        self.append_at(now_ns(), kind, words, bytes);
    }

    pub fn append_at(&mut self, now: u64, kind: Kind, words: &[u64], bytes: &[u8]) {
        self.attempts += 1;
        self.memory_emitted += u64::from(kind.is_memory());
        let cause = if self.flush_gaps(now) {
            match self.write(now, kind, words, bytes) {
                Ok(()) => return,
                Err(cause) => cause,
            }
        } else {
            GapCause::Lost
        };
        self.gaps.add(kind, cause, now);
        self.lost += 1;
    }

    fn write(&mut self, ts: u64, kind: Kind, words: &[u64], bytes: &[u8]) -> Result<(), GapCause> {
        let (Ok(words_len), Ok(bytes_len), Some(payload)) = (
            u16::try_from(words.len()),
            u32::try_from(bytes.len()),
            payload_bytes(words.len(), bytes.len()),
        ) else {
            return Err(GapCause::Omitted);
        };
        let needed = HEADER_BYTES + payload;
        if needed > self.capacity.min(RECORD_BYTES) {
            return Err(GapCause::Omitted);
        }
        if needed > self.capacity - self.used {
            self.seal(true);
        }
        let chunk = self.thread.chunk(self.index);
        if self.used == 0 && chunk.len.load(Ordering::Acquire) != 0 {
            return Err(GapCause::Lost);
        }
        // SAFETY: this writer is the only producer and owns this
        // chunk until seal gives custody to the drain thread.
        let data = unsafe { &mut *chunk.data.get() };
        let dst = &mut data[self.used..self.used + needed];
        dst[..HEADER_BYTES].write_copy_of_slice(&header(
            ts,
            self.thread.tid,
            kind as u16,
            words_len,
            bytes_len,
            self.thread.sequence,
        ));
        for (dst, word) in dst[HEADER_BYTES..].chunks_exact_mut(8).zip(words) {
            dst.write_copy_of_slice(&word.to_le_bytes());
        }
        dst[HEADER_BYTES + words.len() * 8..].write_copy_of_slice(bytes);
        self.used += needed;
        Ok(())
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        self.take_nested();
        if self.gaps.pending {
            let _ = self.thread.tail.set(self.gaps);
        }
        self.seal(false);
        self.thread.attempts.store(self.attempts, Ordering::Relaxed);
        self.thread.lost.store(self.lost, Ordering::Relaxed);
        self.thread
            .memory_emitted
            .store(self.memory_emitted, Ordering::Relaxed);
        self.thread.dead.store(true, Ordering::Release);
    }
}

fn header(
    ts: u64,
    tid: u32,
    kind: u16,
    words: u16,
    bytes: u32,
    sequence: u64,
) -> [u8; HEADER_BYTES] {
    let mut header = [0; HEADER_BYTES];
    header[..8].copy_from_slice(&ts.to_le_bytes());
    header[8..12].copy_from_slice(&tid.to_le_bytes());
    header[12..14].copy_from_slice(&kind.to_le_bytes());
    header[14..16].copy_from_slice(&words.to_le_bytes());
    header[16..20].copy_from_slice(&bytes.to_le_bytes());
    header[20..].copy_from_slice(&sequence.to_le_bytes());
    header
}

/// A writer in use on this thread counts as present.
pub(crate) fn enabled() -> bool {
    ROLLING.with(|slot| slot.borrow().is_some())
        || WRITER.with(|slot| slot.try_borrow().map_or(true, |writer| writer.is_some()))
}

pub(crate) fn now_ns() -> u64 {
    crate::tasks::clock::monotonic_ns()
}

pub(crate) fn append(kind: Kind, words: &[u64], bytes: &[u8]) {
    if ROLLING.with(|slot| {
        if let Some(writer) = slot.borrow().as_ref() {
            writer.append(kind, words, bytes);
            true
        } else {
            false
        }
    }) {
        return;
    }
    WRITER.with(|slot| {
        let Ok(mut slot) = slot.try_borrow_mut() else {
            return nested(kind);
        };
        if let Some(writer) = slot.as_mut() {
            writer.take_nested();
            if writer.tasks || kind.is_untimed() {
                writer.append(kind, words, bytes);
            }
        }
    });
}

pub(super) fn task_state([unit, id]: [u64; 2], state: State, reason: Reason, object: u64) {
    let tag = match state {
        State::Ready => 0,
        State::Running => 1,
        State::Waiting | State::ChannelDeadline | State::CellChannelDeadline => 2,
        State::Provider => 3,
        State::Ended => 4,
    };
    append(Kind::State, &[unit, id, tag, reason as u64, object], &[]);
}

struct Shared {
    rolling: Option<Arc<rolling::Recorder>>,
    tasks: bool,
    chunk_bytes: usize,
    burst_bytes: Arc<AtomicUsize>,
    live_memory: bool,
    memory: bool,
    /// Workers publish their buffers at startup. Hooks access only TLS.
    new_threads: Mutex<Vec<Arc<Thread>>>,
    registered: AtomicU64,
    done: AtomicBool,
    /// The drain waits here between passes; the run's end wakes it.
    drain: crate::host::park::Parker,
}

impl Shared {
    fn finite(chunk_bytes: usize, tasks: bool, memory: bool, live_memory: bool) -> Arc<Self> {
        Arc::new(Self {
            rolling: None,
            tasks,
            chunk_bytes,
            burst_bytes: Arc::new(MAX_CHUNK_BYTES.into()),
            live_memory,
            memory,
            registered: AtomicU64::new(0),
            new_threads: Mutex::default(),
            done: AtomicBool::new(false),
            drain: crate::host::park::Parker::new(),
        })
    }
}

/// Register before executing tasks. Nested schedulers reuse the same thread's
/// chunks. The guard closes that thread's final chunk outside program code.
pub struct Worker(bool);

impl Worker {
    pub fn enter() -> Self {
        if enabled() {
            return Self(false);
        }
        let Some(shared) = RUN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
        else {
            return Self(false);
        };
        let tid = crate::host::sys::thread_id() as u32;
        if let Some(recorder) = &shared.rolling {
            ROLLING.set(Some(recorder.register(tid)));
            return Self(true);
        }
        let (mut thread, capacity) = match Thread::new(tid, shared.chunk_bytes) {
            Ok(thread) => (thread, shared.chunk_bytes),
            #[expect(clippy::unwrap_used, reason = "zero capacity allocates nothing")]
            Err(_) => (Thread::new(tid, 0).unwrap(), 0),
        };
        let mut threads = shared
            .new_threads
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if shared.done.load(Ordering::Acquire) {
            return Self(false);
        }
        thread.sequence = shared.registered.fetch_add(1, Ordering::Relaxed);
        let slot = Arc::new(thread);
        threads.push(slot.clone());
        drop(threads);
        let mut writer = Writer::new(slot, capacity, shared.tasks);
        writer.drain = Some(shared.clone());
        install(Some(writer));
        Self(true)
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        if self.0 {
            ROLLING.set(None);
            install(None);
        }
    }
}

pub struct Run {
    shared: Arc<Shared>,
    drain: Option<JoinHandle<io::Result<()>>>,
    sampler: Option<(Arc<AtomicBool>, JoinHandle<()>)>,
}

/// Sample this process's running threads `hz` times a second as
/// [`Kind::CpuSample`] records until `stop`.
fn sample_cpu(hz: u64, stop: &AtomicBool) {
    let mut sampler = match sampler() {
        Ok(sampler) => sampler,
        Err(error) => {
            eprintln!("hirsel: cannot sample CPU: {error}");
            return;
        }
    };
    let _worker = Worker::enter();
    let interval = Duration::from_nanos(1_000_000_000 / hz);
    let mut stack = Box::new(Stack {
        tid: 0,
        truncated: false,
        len: 0,
        pcs: [0; Stack::DEPTH],
    });
    let mut words = vec![0u64; 3 + Stack::DEPTH];
    let mut frames = Vec::with_capacity(1 + 4 * Stack::DEPTH);
    let mut last = now_ns();
    while !stop.load(Ordering::Acquire) {
        thread::sleep(interval);
        let now = now_ns();
        let period = now - last;
        last = now;
        sampler.round(&mut stack, &mut |stack| {
            words[0] = stack.tid & u64::from(u32::MAX);
            words[1] = period;
            words[2] = u64::from(stack.truncated);
            words[3..3 + stack.len].copy_from_slice(&stack.pcs[..stack.len]);
            append(Kind::CpuSample, &words[..3 + stack.len], &[]);
            // The pair the PC table gives now: the image may be gone when the
            // profile is read.
            frames.clear();
            frames.push(words[0]);
            if crate::code::frames(&stack.pcs[..stack.len], &mut frames) > 0 {
                append(Kind::CodeFrames, &frames, &[]);
            }
        });
    }
}

impl Run {
    #[cfg(feature = "record")]
    pub fn start_replay() -> Option<Self> {
        Self::start_with(true)
    }

    /// Call before taking the environment grant snapshot. The generated
    /// process entry owns access to the environment at that point.
    pub fn start() -> Option<Self> {
        Self::start_with(false)
    }

    fn start_with(replay: bool) -> Option<Self> {
        let path = std::env::var_os("HIRSEL_PROFILE")?;
        let rolling = std::env::var_os("HIRSEL_OBSERVER_RECORDER_BYTES");
        let delay = std::env::var_os("HIRSEL_OBSERVER_SNAPSHOT_AFTER_NS");
        let size = std::env::var_os("HIRSEL_PROFILE_CHUNK_BYTES");
        let memory = match crate::mem_prof::read_settings() {
            Ok(settings) => settings,
            Err(reason) => {
                eprintln!("hirsel: {reason}");
                return None;
            }
        };
        let rss_ns = memory.as_ref().map_or(0, |m| m.policy.rss_ms * 1_000_000);
        if !replay && memory.as_ref().is_some_and(|settings| !settings.sampled) {
            eprintln!(
                "hirsel: a live memory profile is sampled; record a tape and use 'hirsel prof replay --mem=exact'"
            );
            return None;
        }
        let tasks = std::env::var_os("HIRSEL_PROFILE_TASKS").is_none_or(|value| value != "0");
        let hz = std::env::var_os("HIRSEL_PROFILE_CPU_HZ");
        // SAFETY: the generated executable calls this at process entry.
        unsafe {
            std::env::remove_var("HIRSEL_PROFILE");
            std::env::remove_var("HIRSEL_OBSERVER_RECORDER_BYTES");
            std::env::remove_var("HIRSEL_OBSERVER_SNAPSHOT_AFTER_NS");
            std::env::remove_var("HIRSEL_PROFILE_CHUNK_BYTES");
            std::env::remove_var("HIRSEL_PROFILE_TASKS");
            std::env::remove_var("HIRSEL_PROFILE_CPU_HZ");
        }
        let hz = match hz {
            None => None,
            Some(value) => match value.to_str().and_then(|text| text.parse::<u64>().ok()) {
                Some(hz @ 1..=1_000_000) if !replay => Some(hz),
                _ => {
                    eprintln!(
                        "hirsel: HIRSEL_PROFILE_CPU_HZ requires 1 to 1000000 samples a second"
                    );
                    return None;
                }
            },
        };
        if rolling.is_some() || delay.is_some() {
            if replay
                || !tasks
                || memory.is_some()
                || (hz.is_some() && crate::host::ROLLING_CPU_IMAGE.is_none())
                || rolling.is_none()
            {
                eprintln!("hirsel: rolling capture requires live runtime tasks only");
                return None;
            }
            let budget = rolling.and_then(|s| s.to_str()?.parse().ok()).unwrap_or(0);
            let threshold = delay.map(|s| s.to_str().and_then(|v| v.parse().ok()).unwrap_or(0));
            return rolling::start(std::path::Path::new(&path), budget, threshold, hz)
                .map_err(|error| eprintln!("hirsel: cannot start rolling profile: {error}"))
                .ok();
        }
        let live_memory = !replay && memory.is_some();
        let default_size = if live_memory {
            LIVE_MEMORY_CHUNK_BYTES
        } else {
            DEFAULT_CHUNK_BYTES
        };
        let size = size.map_or(Some(default_size), |value| {
            value
                .to_str()?
                .parse::<usize>()
                .ok()
                .filter(|size| (RECORD_BYTES..=MAX_CHUNK_BYTES).contains(size))
        });
        let Some(size) = size else {
            eprintln!(
                "hirsel: HIRSEL_PROFILE_CHUNK_BYTES requires {RECORD_BYTES} to {MAX_CHUNK_BYTES} bytes"
            );
            return None;
        };
        match Self::open(path, size, tasks, memory.is_some(), live_memory, rss_ns) {
            Ok(mut run) => {
                if let Some(hz) = hz {
                    let stop = Arc::new(AtomicBool::new(false));
                    let flag = stop.clone();
                    match thread::Builder::new()
                        .name("hirsel-sampler".into())
                        .spawn(move || sample_cpu(hz, &flag))
                    {
                        Ok(handle) => run.sampler = Some((stop, handle)),
                        Err(error) => eprintln!("hirsel: cannot sample CPU: {error}"),
                    }
                }
                match memory {
                    Some(settings) if replay => crate::mem_prof::start(settings),
                    Some(settings) => crate::mem_prof::start_live(settings),
                    None => {}
                }
                Some(run)
            }
            Err(error) => {
                eprintln!("hirsel: cannot start runtime profile: {error}");
                None
            }
        }
    }

    fn open(
        path: impl AsRef<std::path::Path>,
        chunk_bytes: usize,
        tasks: bool,
        memory: bool,
        live_memory: bool,
        rss_ns: u64,
    ) -> io::Result<Self> {
        let mut output = BufWriter::new(File::options().write(true).truncate(true).open(path)?);
        output.write_all(&MAGIC)?;
        if let Some(maps) = crate::host::sys::mappings() {
            let stamp = now_ns();
            let pid = std::process::id();
            for line in maps
                .split(|&byte| byte == b'\n')
                .filter(|line| !line.is_empty())
            {
                let len = u32::try_from(line.len()).map_err(io::Error::other)?;
                output.write_all(&header(stamp, pid, Kind::Mapping as u16, 0, len, u64::MAX))?;
                output.write_all(line)?;
            }
        }
        output.flush()?;
        let shared = Shared::finite(chunk_bytes, tasks, memory, live_memory);
        let drain = output::start(shared.clone(), output, rss_ns)?;
        *RUN.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(shared.clone());
        crate::prof_units::start_units(tasks);
        Ok(Self {
            shared,
            drain: Some(drain),
            sampler: None,
        })
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        if let Some((stop, sampler)) = self.sampler.take() {
            stop.store(true, Ordering::Release);
            #[expect(
                clippy::disallowed_methods,
                reason = "a stopped sampler is reported, not unwrapped"
            )]
            let sampled = sampler.join();
            if sampled.is_err() {
                eprintln!("hirsel: CPU sampler stopped");
            }
        }
        // Every runtime worker has returned, so all registered chunks are sealed.
        if crate::mem_prof::enabled() {
            let _worker = Worker::enter();
            crate::mem_prof::finish();
        }
        crate::prof_units::stop_units();
        *RUN.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        self.shared.done.store(true, Ordering::Release);
        #[expect(clippy::unwrap_used, reason = "a run drops its drain thread once")]
        let drain = self.drain.take().unwrap();
        self.shared.drain.unpark();
        #[expect(
            clippy::disallowed_methods,
            reason = "a stopped writer is reported, not unwrapped"
        )]
        let drained = drain.join();
        match drained {
            Ok(Ok(())) => {}
            Ok(Err(error)) => eprintln!("hirsel: cannot finish runtime profile: {error}"),
            Err(_) => eprintln!("hirsel: runtime profile writer stopped"),
        }
    }
}

fn drain(shared: &Shared, mut output: impl Write, rss_ns: u64) -> io::Result<()> {
    let mut threads: Vec<(Arc<Thread>, usize)> = Vec::new();
    let mut next_rss = 0;
    let mut peak = None::<Arc<crate::mem_prof::Residency>>;
    let mut last = None;
    loop {
        let done = shared.done.load(Ordering::Acquire);
        threads.extend(
            shared
                .new_threads
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .drain(..)
                .map(|thread| (thread, 0)),
        );
        let mut index = 0;
        while index < threads.len() {
            let (worker, next) = &mut threads[index];
            let dead = worker.dead.load(Ordering::Acquire);
            worker.drain(next, &mut output)?;
            if dead {
                loss_footer(&mut output, worker)?;
                let added = worker
                    .extra
                    .iter()
                    .take_while(|slot| slot.get().is_some())
                    .count();
                threads.swap_remove(index);
                shared
                    .burst_bytes
                    .fetch_add(added * shared.chunk_bytes, Ordering::Relaxed);
            } else {
                index += 1;
            }
        }
        if done {
            for (label, snapshot) in [peak, last].into_iter().enumerate() {
                if let Some(snapshot) = snapshot {
                    write_residency(&mut output, label as u64, &snapshot)?;
                }
            }
            end(
                &mut output,
                shared.registered.load(Ordering::Relaxed),
                shared.tasks,
                shared.memory,
            )?;
            return output.flush();
        }
        if shared.live_memory {
            let now = now_ns();
            if now >= next_rss
                && let Some(read) = crate::mem_prof::residency()
            {
                next_rss = now.saturating_add(rss_ns);
                let read = Arc::new(read);
                if peak.as_ref().is_none_or(|peak| read.rss > peak.rss) {
                    peak = Some(read.clone());
                }
                last = Some(read);
            }
        }
        let pass = crate::tasks::clock::monotonic_ns().saturating_add(1_000_000);
        shared.drain.park(Some(pass));
    }
}

fn write_residency(
    output: &mut impl Write,
    label: u64,
    read: &crate::mem_prof::Residency,
) -> io::Result<()> {
    output.write_all(&header(
        read.timestamp,
        0,
        Kind::ResidentSnapshot as u16,
        2,
        0,
        u64::MAX,
    ))?;
    output.write_all(&label.to_le_bytes())?;
    output.write_all(&read.rss.to_le_bytes())?;
    for &(id, bytes) in &read.samples {
        output.write_all(&header(
            read.timestamp,
            0,
            Kind::ResidentMember as u16,
            3,
            0,
            u64::MAX,
        ))?;
        output.write_all(&label.to_le_bytes())?;
        output.write_all(&id.to_le_bytes())?;
        output.write_all(&bytes.to_le_bytes())?;
    }
    Ok(())
}

static NEXT_RUN: AtomicU64 = AtomicU64::new(1);

pub(crate) fn run_id() -> u64 {
    NEXT_RUN.fetch_add(1, Ordering::Relaxed)
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u64)]
pub enum Reason {
    None = 0,
    ChannelRecv = 1,
    ChannelSend = 2,
    Join = 3,
    Timer = 4,
    ProviderIo = 5,
    StepSlice = 6,
}

#[derive(Clone, Copy)]
#[repr(u64)]
pub enum WakeSource {
    Task = 1,
    Timer = 2,
    Net = 3,
    Cancel = 4,
    Unknown = 5,
}

pub struct HostInterval([u64; 3]);

impl HostInterval {
    pub fn begin([unit, task]: [u64; 2], site: u64) -> Self {
        let interval = Self([unit, task, site]);
        append(Kind::HostBegin, &interval.0, &[]);
        interval
    }
}

impl Drop for HostInterval {
    fn drop(&mut self) {
        append(Kind::HostEnd, &self.0, &[]);
    }
}

#[derive(Clone, Copy)]
#[repr(u64)]
pub enum Phase {
    Wait = 1,
    Issue = 2,
    Resume = 3,
    Deliver = 4,
    Abort = 5,
}

pub struct Callback {
    token: u64,
    phase: Phase,
    start: u64,
}

impl Callback {
    pub fn begin(token: u64, phase: Phase) -> Self {
        Self {
            token,
            phase,
            start: timing_start(),
        }
    }
}

impl Drop for Callback {
    fn drop(&mut self) {
        if self.start != 0 {
            append(
                Kind::IoCallback,
                &[
                    self.token,
                    self.phase as u64,
                    now_ns().saturating_sub(self.start),
                ],
                &[],
            );
        }
    }
}

pub(crate) fn timing_start() -> u64 {
    if ROLLING.with(|slot| slot.borrow().is_some())
        || WRITER.with(|slot| {
            slot.try_borrow().map_or(true, |writer| {
                writer.as_ref().is_some_and(|writer| writer.tasks)
            })
        })
    {
        now_ns()
    } else {
        0
    }
}

pub(crate) fn pending(token: u64, start: u64) {
    if start != 0 {
        append(
            Kind::IoPending,
            &[token, now_ns().saturating_sub(start)],
            &[],
        );
    }
}

#[cfg(feature = "testing")]
pub mod testing {
    pub use super::rolling::harness;
    use super::*;

    /// Run `emit` while this thread's writer is in use, as code reached from
    /// inside the writer would.
    pub fn while_writing(emit: impl FnOnce()) {
        WRITER.with(|slot| {
            let _in_use = slot.borrow_mut();
            emit();
        });
    }

    /// A runtime stream built by the production chunk writer: one writer per
    /// worker TID, drained in the order the test chooses, then LOSS footers
    /// and END as the drain thread writes them.
    pub struct Stream {
        chunk_bytes: usize,
        workers: Vec<(Arc<Thread>, Option<Writer>, usize)>,
        bytes: Vec<u8>,
        blocked: Option<(output::Collector, output::Sink)>,
        shared: Arc<Shared>,
    }

    impl Stream {
        pub fn new(chunk_bytes: usize) -> Self {
            Self {
                chunk_bytes,
                workers: Vec::new(),
                bytes: MAGIC.to_vec(),
                blocked: None,
                shared: Shared::finite(chunk_bytes, true, false, false),
            }
        }

        #[expect(clippy::unwrap_used, reason = "test helper: failure fails the test")]
        fn writer(&mut self, tid: u32) -> &mut Writer {
            let index = match self
                .workers
                .iter()
                .position(|(thread, ..)| thread.tid == tid)
            {
                Some(index) => index,
                None => {
                    let mut thread = Thread::new(tid, self.chunk_bytes).unwrap();
                    thread.sequence = self.workers.len() as u64;
                    let thread = Arc::new(thread);
                    let mut writer = Writer::new(thread.clone(), self.chunk_bytes, true);
                    writer.drain = Some(self.shared.clone());
                    self.workers.push((thread, Some(writer), 0));
                    self.workers.len() - 1
                }
            };
            self.workers[index].1.as_mut().unwrap()
        }

        /// Run `emit` with worker `tid`'s writer as this thread's writer.
        pub fn on_this_thread(&mut self, tid: u32, emit: impl FnOnce()) {
            self.writer(tid);
            #[expect(clippy::unwrap_used, reason = "writer(tid) registered it")]
            let (_, slot, _) = self
                .workers
                .iter_mut()
                .find(|(thread, ..)| thread.tid == tid)
                .unwrap();
            install(slot.take());
            emit();
            TASKS.set(false);
            *slot = WRITER.take();
        }

        pub fn record(&mut self, tid: u32, ts: u64, kind: Kind, words: &[u64]) {
            self.writer(tid).append_at(ts, kind, words, &[]);
        }

        #[expect(clippy::unwrap_used, reason = "test helper: failure fails the test")]
        pub fn block_file(&mut self, blocked: bool) {
            if blocked {
                assert!(self.blocked.is_none());
                self.blocked = Some(output::channel(&self.shared.burst_bytes).unwrap());
            } else {
                let (mut collector, sink) = self.blocked.take().unwrap();
                collector.flush().unwrap();
                drop(collector);
                sink.finish(&mut self.bytes).unwrap();
            }
        }

        /// Copy each sealed chunk of every worker, as one drain pass does.
        #[expect(clippy::unwrap_used, reason = "test helper: failure fails the test")]
        pub fn drain(&mut self) {
            for (thread, _, next) in &mut self.workers {
                if let Some((collector, _)) = &mut self.blocked {
                    thread.drain(next, collector).unwrap();
                } else {
                    thread.drain(next, &mut self.bytes).unwrap();
                }
            }
        }

        #[expect(clippy::unwrap_used, reason = "test helper: failure fails the test")]
        pub fn finish(mut self) -> Vec<u8> {
            assert!(self.blocked.is_none());
            for (_, writer, _) in &mut self.workers {
                drop(writer.take());
            }
            self.drain();
            for (thread, ..) in &self.workers {
                loss_footer(&mut self.bytes, thread).unwrap();
            }
            end(&mut self.bytes, self.workers.len() as u64, true, false).unwrap();
            self.bytes
        }
    }

    /// One block left after the rings grow. This forces the collector to
    /// take the same block back for every subsequent file write.
    #[expect(clippy::unwrap_used, reason = "test helper: failure fails the test")]
    pub fn drain_file(file: File, events: u64) -> io::Result<()> {
        let shared = Shared::finite(RECORD_BYTES, true, false, false);
        shared.burst_bytes.store(3 << 20, Ordering::Relaxed);
        let thread = Arc::new(Thread::new(1, RECORD_BYTES).unwrap());
        let mut writer = Writer::new(thread.clone(), RECORD_BYTES, true);
        writer.drain = Some(shared.clone());
        for i in 1..=events {
            writer.append_at(i, Kind::Mark, &[1, 0, 1, i, 1, 0, 0], &[]);
        }
        drop(writer);
        assert_eq!(shared.burst_bytes.load(Ordering::Relaxed), 1 << 20);
        shared.new_threads.lock().unwrap().push(thread);
        shared.registered.store(1, Ordering::Relaxed);
        shared.done.store(true, Ordering::Release);
        let mut output = BufWriter::new(file);
        output.write_all(&MAGIC)?;
        #[expect(clippy::disallowed_methods, reason = "the test joins its file writer")]
        let result = output::start(shared.clone(), output, 0)?.join().unwrap();
        if result.is_ok() {
            assert_eq!(shared.burst_bytes.load(Ordering::Relaxed), 3 << 20);
        }
        result
    }

    /// Write mapping records through the production chunk writer, then end the
    /// stream cleanly. Cross-crate format tests use this to exercise the same
    /// writer the runtime uses; a record the writer refuses is absent.
    #[expect(clippy::unwrap_used, reason = "test helper: failure fails the test")]
    pub fn mapping_stream(chunk_bytes: usize, payloads: &[&[u8]]) -> Vec<u8> {
        let thread = Arc::new(Thread::new(3, chunk_bytes).unwrap());
        let mut writer = Writer::new(thread.clone(), chunk_bytes, true);
        for payload in payloads {
            writer.append(Kind::Mapping, &[], payload);
        }
        drop(writer);
        let mut stream = MAGIC.to_vec();
        thread.drain(&mut 0, &mut stream).unwrap();
        loss_footer(&mut stream, &thread).unwrap();
        end(&mut stream, 1, true, false).unwrap();
        stream
    }
}
