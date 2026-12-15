//! The trusted writer of packed module products.
//!
//! Only the writer commits a result. A product is a sealed anonymous file the
//! writer filled, sealed and hashed itself; readers get a read-only handle to
//! it. No caller-supplied path, directory or environment variable can supply
//! or replace a product. One producer runs per key; other requests for that
//! key wait with their own deadline and cancellation and share its outcome.
use hirsel_core_ids::ContentHash;
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use super::NativeStop;

#[derive(Clone, Copy, Debug)]
pub(crate) struct WriterLimits {
    pub waiters: usize,
    pub producers: usize,
    pub product_bytes: u64,
    pub retained_bytes: u64,
}

impl WriterLimits {
    pub(crate) const INSTALLED: Self = Self {
        waiters: 64,
        producers: 2,
        product_bytes: 1 << 30,
        retained_bytes: 2 << 30,
    };

    pub(crate) fn for_memory_limit(limit: Option<u64>) -> Self {
        let Some(limit) = limit else {
            return Self::INSTALLED;
        };
        let producers = if limit <= 2 << 30 {
            1
        } else {
            Self::INSTALLED.producers
        };
        let retained_bytes = (limit / 8).min(Self::INSTALLED.retained_bytes);
        Self {
            producers,
            retained_bytes,
            ..Self::INSTALLED
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Provenance {
    pub recipe: ContentHash,
    pub toolchain: ContentHash,
}

#[derive(Debug)]
pub(crate) struct Product {
    pub file: File,
    pub key: ContentHash,
    pub provenance: Provenance,
    pub digest: ContentHash,
    pub len: u64,
    pub built: bool,
    pub work: crate::meter::trace::AssemblyWork,
}

struct Entry {
    sealed: hirsel_host_tools::SealedFile,
    provenance: Provenance,
    digest: ContentHash,
    len: u64,
    work: crate::meter::trace::AssemblyWork,
    used: AtomicU64,
}

impl Entry {
    fn open(&self, key: ContentHash, built: bool) -> io::Result<Product> {
        Ok(Product {
            file: File::open(self.sealed.path()?)?,
            key,
            provenance: self.provenance,
            digest: self.digest,
            len: self.len,
            built,
            work: self.work,
        })
    }
}

#[derive(Clone)]
enum Shared {
    Absent,
    Ready(Arc<Entry>),
    Pack7 {
        row: u32,
        symbol: &'static str,
        class: &'static str,
    },
    Failed(String),
}

#[derive(Default)]
struct Flight {
    waiters: usize,
    outcome: Option<Shared>,
}

#[derive(Default)]
struct State {
    index: HashMap<ContentHash, Arc<Entry>>,
    flights: HashMap<ContentHash, Arc<Mutex<Flight>>>,
    producers: usize,
    retained: u64,
    clock: u64,
}

pub struct ProductWriter {
    limits: WriterLimits,
    state: Mutex<State>,
    changed: Condvar,
}

/// A build fills `output` (a path naming the writer's anonymous file) and
/// reports the digest it computed, or `None` when no product applies.
pub(crate) type Build<'a> =
    dyn FnOnce(&std::path::Path) -> Result<Option<ContentHash>, NativeStop> + 'a;

fn installed_memory_limit() -> Option<u64> {
    let guard = hirsel_guard::limit();
    let cgroup = hirsel_host_tools::cgroup_membership(None)
        .ok()
        .and_then(|text| {
            text.lines()
                .find_map(|line| line.strip_prefix("0::"))
                .and_then(|rel| {
                    let mut path = std::path::PathBuf::from("/sys/fs/cgroup");
                    let rel = rel.trim_start_matches('/');
                    if !rel.is_empty() {
                        path.push(rel);
                    }
                    let mut min: Option<u64> = None;
                    loop {
                        if let Ok(raw) = std::fs::read_to_string(path.join("memory.max"))
                            && let Ok(bytes) = raw.trim().parse::<u64>()
                        {
                            min = Some(min.map_or(bytes, |m| m.min(bytes)));
                        }
                        if path == std::path::Path::new("/sys/fs/cgroup") || !path.pop() {
                            break;
                        }
                    }
                    min
                })
        });
    match (guard, cgroup) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

/// This process's writer. A host that serves products to other processes
/// hands out read-only handles from this writer.
pub fn installed() -> &'static ProductWriter {
    static WRITER: std::sync::OnceLock<ProductWriter> = std::sync::OnceLock::new();
    WRITER.get_or_init(|| {
        ProductWriter::new(WriterLimits::for_memory_limit(installed_memory_limit()))
    })
}

const POLL: Duration = Duration::from_millis(20);

fn stopped(deadline: Option<Instant>, cancel: Option<&AtomicBool>) -> Option<NativeStop> {
    if cancel.is_some_and(|cancel| cancel.load(Ordering::Acquire)) {
        return Some(NativeStop::Input(io::Error::new(
            io::ErrorKind::Interrupted,
            "the packed module request was cancelled",
        )));
    }
    if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
        return Some(NativeStop::Input(io::Error::new(
            io::ErrorKind::TimedOut,
            "the packed module request passed its deadline",
        )));
    }
    None
}

fn pause(deadline: Option<Instant>) -> Duration {
    deadline.map_or(POLL, |deadline| {
        deadline.saturating_duration_since(Instant::now()).min(POLL)
    })
}

impl Shared {
    fn answer(self, key: ContentHash, built: bool) -> Result<Option<Product>, NativeStop> {
        match self {
            Self::Absent => Ok(None),
            Self::Ready(entry) => Ok(Some(entry.open(key, built)?)),
            Self::Pack7 { row, symbol, class } => Err(NativeStop::Pack7 { row, symbol, class }),
            Self::Failed(why) => Err(NativeStop::Input(io::Error::other(why))),
        }
    }
}

struct Producing<'w> {
    writer: &'w ProductWriter,
    key: ContentHash,
    flight: Arc<Mutex<Flight>>,
    done: bool,
}

impl Producing<'_> {
    fn finish(&mut self, outcome: Shared) {
        let mut state = self.writer.lock();
        if let Shared::Ready(entry) = &outcome {
            self.writer.admit(&mut state, self.key, entry.clone());
        }
        state.flights.remove(&self.key);
        state.producers -= 1;
        self.flight
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .outcome = Some(outcome);
        self.done = true;
        drop(state);
        self.writer.changed.notify_all();
    }
}

impl Drop for Producing<'_> {
    fn drop(&mut self) {
        if !self.done {
            self.finish(Shared::Failed(
                "the packed module producer stopped before finishing".into(),
            ));
        }
    }
}

impl ProductWriter {
    pub(crate) fn new(limits: WriterLimits) -> Self {
        Self {
            limits,
            state: Mutex::default(),
            changed: Condvar::new(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn retained_bytes(&self) -> u64 {
        self.lock().retained
    }

    pub(crate) fn evict(&self, key: ContentHash) {
        let mut state = self.lock();
        if let Some(entry) = state.index.remove(&key) {
            state.retained -= entry.len;
        }
    }

    fn admit(&self, state: &mut State, key: ContentHash, entry: Arc<Entry>) {
        if entry.len > self.limits.retained_bytes {
            return;
        }
        while state.retained + entry.len > self.limits.retained_bytes {
            let Some(oldest) = state
                .index
                .iter()
                .min_by_key(|(_, entry)| entry.used.load(Ordering::Relaxed))
                .map(|(key, _)| *key)
            else {
                break;
            };
            let evicted = state.index.remove(&oldest).expect("indexed entry");
            state.retained -= evicted.len;
        }
        state.clock += 1;
        entry.used.store(state.clock, Ordering::Relaxed);
        state.retained += entry.len;
        state.index.insert(key, entry);
    }

    /// The product for `key`: an indexed hit, the outcome of the producer
    /// already running for it, or the result of running `build` as its one
    /// producer.
    pub(crate) fn obtain(
        &self,
        key: ContentHash,
        provenance: Provenance,
        deadline: Option<Instant>,
        cancel: Option<&AtomicBool>,
        build: Box<Build<'_>>,
    ) -> Result<Option<Product>, NativeStop> {
        let mut state = self.lock();
        loop {
            if let Some(stop) = stopped(deadline, cancel) {
                return Err(stop);
            }
            if let Some(entry) = state.index.get(&key).cloned() {
                if entry.provenance != provenance {
                    return Err(NativeStop::Input(io::Error::other(
                        "a packed module product disagrees with its build identity",
                    )));
                }
                state.clock += 1;
                entry.used.store(state.clock, Ordering::Relaxed);
                drop(state);
                return Ok(Some(entry.open(key, false)?));
            }
            if let Some(flight) = state.flights.get(&key).cloned() {
                drop(state);
                return self.wait(key, &flight, deadline, cancel);
            }
            if state.producers < self.limits.producers {
                break;
            }
            state = self
                .changed
                .wait_timeout(state, pause(deadline))
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
        let flight = Arc::new(Mutex::new(Flight::default()));
        state.flights.insert(key, flight.clone());
        state.producers += 1;
        drop(state);
        let mut producing = Producing {
            writer: self,
            key,
            flight,
            done: false,
        };
        let outcome = match self.produce(provenance, build) {
            Ok(outcome) => outcome,
            Err(stop) => {
                producing.finish(match &stop {
                    NativeStop::Pack7 { row, symbol, class } => Shared::Pack7 {
                        row: *row,
                        symbol,
                        class,
                    },
                    other => Shared::Failed(other.to_string()),
                });
                return Err(stop);
            }
        };
        producing.finish(outcome.clone());
        if let Some(stop) = stopped(deadline, cancel) {
            return Err(stop);
        }
        outcome.answer(key, true)
    }

    fn wait(
        &self,
        key: ContentHash,
        flight: &Mutex<Flight>,
        deadline: Option<Instant>,
        cancel: Option<&AtomicBool>,
    ) -> Result<Option<Product>, NativeStop> {
        {
            let mut joined = flight.lock().unwrap_or_else(|e| e.into_inner());
            if joined.outcome.is_none() {
                if joined.waiters >= self.limits.waiters {
                    return Err(NativeStop::Input(io::Error::new(
                        io::ErrorKind::ResourceBusy,
                        "too many requests wait for one packed module",
                    )));
                }
                joined.waiters += 1;
            }
        }
        let leave = || {
            let mut joined = flight.lock().unwrap_or_else(|e| e.into_inner());
            joined.waiters = joined.waiters.saturating_sub(1);
            joined.outcome.clone()
        };
        let mut state = self.lock();
        loop {
            let outcome = flight
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .outcome
                .clone();
            if let Some(outcome) = outcome {
                drop(state);
                leave();
                return outcome.answer(key, false);
            }
            if let Some(stop) = stopped(deadline, cancel) {
                drop(state);
                leave();
                return Err(stop);
            }
            state = self
                .changed
                .wait_timeout(state, pause(deadline))
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }

    fn produce(&self, provenance: Provenance, build: Box<Build<'_>>) -> Result<Shared, NativeStop> {
        let mut sealed = hirsel_host_tools::SealedFile::new(c"hirsel-packed-module")?;
        let tally = crate::meter::trace::tally();
        let Some(reported) = build(&sealed.path()?)? else {
            return Ok(Shared::Absent);
        };
        let work = tally.work();
        drop(tally);
        sealed.seal()?;
        let len = sealed.file().metadata()?.len();
        if len > self.limits.product_bytes {
            return Err(NativeStop::Input(io::Error::other(format!(
                "a packed module of {len} bytes exceeds the writer's {} byte limit",
                self.limits.product_bytes
            ))));
        }
        let mut bytes = Vec::new();
        bytes.try_reserve_exact(len as usize).map_err(|_| {
            NativeStop::Input(io::Error::new(
                io::ErrorKind::OutOfMemory,
                "could not reserve a packed module's bytes",
            ))
        })?;
        File::open(sealed.path()?)?.read_to_end(&mut bytes)?;
        if bytes.len() as u64 != len {
            return Err(NativeStop::Input(io::Error::other(
                "a packed module changed length while sealed",
            )));
        }
        let digest = hirsel_mod::digest(&bytes);
        if digest != reported {
            return Err(NativeStop::Input(io::Error::other(
                "a packed module's bytes disagree with the digest its build reported",
            )));
        }
        Ok(Shared::Ready(Arc::new(Entry {
            sealed,
            provenance,
            digest,
            len,
            work,
            used: AtomicU64::new(0),
        })))
    }
}

#[cfg(test)]
#[path = "writer_laws.rs"]
mod laws;
