//! Shared content-addressed blob reader with a bounded LRU cache for replay.
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use super::file::ProviderFile;
use super::{Inner, format};
use hirsel_rt_kernel::recording::fault::Fault;

const MAX_CACHE_BYTES: usize = 64 << 20;
const MAX_CACHE_ENTRIES: usize = 256;
const MAX_IDLE_FILES: usize = 16;

struct BlobCache {
    /// Pooled tape handles checked out only while performing host I/O outside
    /// the cache mutex. Holding `BlobStore::cache` across `ProviderFile::open`
    /// or `read_at` would deadlock a single-worker pool (`workers = 1`) when
    /// a parked unit holds the mutex and the next unit on that worker calls
    /// `BlobStore::get`.
    idle_files: Vec<ProviderFile>,
    entries: HashMap<[u8; 32], (format::BlobKind, Arc<[u8]>)>,
    order: VecDeque<[u8; 32]>,
    bytes: usize,
}

impl BlobCache {
    fn new() -> Self {
        Self {
            idle_files: Vec::new(),
            entries: HashMap::new(),
            order: VecDeque::new(),
            bytes: 0,
        }
    }

    fn get(&mut self, digest: &[u8; 32]) -> Option<(format::BlobKind, Arc<[u8]>)> {
        let (kind, body) = self.entries.get(digest)?;
        let res = (*kind, Arc::clone(body));
        if let Some(pos) = self.order.iter().position(|d| d == digest) {
            self.order.remove(pos);
            self.order.push_back(*digest);
        }
        Some(res)
    }

    fn insert(&mut self, digest: [u8; 32], kind: format::BlobKind, body: Arc<[u8]>) {
        if body.len() > MAX_CACHE_BYTES || self.entries.contains_key(&digest) {
            return;
        }
        while (self.bytes + body.len() > MAX_CACHE_BYTES || self.entries.len() >= MAX_CACHE_ENTRIES)
            && let Some(oldest) = self.order.pop_front()
        {
            if let Some((_, evicted)) = self.entries.remove(&oldest) {
                self.bytes = self.bytes.saturating_sub(evicted.len());
            }
        }
        self.bytes += body.len();
        self.entries.insert(digest, (kind, body));
        self.order.push_back(digest);
    }
}

/// Shared across root and all parallel helper threads in one replay run so an
/// N-way fan-out `Shared[Bytes]` blob is read and SHA-256 verified once.
pub(super) struct BlobStore {
    index: format::BlobIndex,
    origin: Option<(Inner, Vec<u8>)>,
    cache: Mutex<BlobCache>,
}

impl BlobStore {
    pub(super) fn new(index: format::BlobIndex, origin: (Inner, Vec<u8>)) -> Arc<Self> {
        Arc::new(Self {
            index,
            origin: Some(origin),
            cache: Mutex::new(BlobCache::new()),
        })
    }

    pub(super) fn get(&self, digest: &[u8; 32]) -> Result<(format::BlobKind, Arc<[u8]>), Fault> {
        let mut file = {
            let mut cache = self
                .cache
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some(hit) = cache.get(digest) {
                return Ok(hit);
            }
            cache.idle_files.pop()
        };
        if self.index.get(digest).is_none() {
            if let Some(file) = file {
                self.return_file(file);
            }
            return Err(if self.index.is_partial() {
                Fault::Truncated(0)
            } else {
                Fault::Corrupt
            });
        }
        if file.is_none() {
            let Some((dir, name)) = &self.origin else {
                return Err(Fault::Corrupt);
            };
            // SAFETY: the replay directory provider stays pinned for the run.
            file = Some(unsafe { ProviderFile::open(*dir, 0, name) }.map_err(Fault::Io)?);
        }
        let Some(file) = file else {
            return Err(Fault::Corrupt);
        };
        let read = self
            .index
            .read_blob(digest, |offset, buf| file.read_at(offset, buf));
        self.return_file(file);
        let (kind, body) = match read {
            Ok(blob) => blob,
            Err(format::ReadError::Format(stop)) => return Err(Fault::stopped(stop, 0)),
            Err(format::ReadError::Source(io)) => return Err(Fault::Io(io)),
        };
        let shared: Arc<[u8]> = Arc::from(body);
        {
            let mut cache = self
                .cache
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            cache.insert(*digest, kind, Arc::clone(&shared));
        }
        Ok((kind, shared))
    }

    fn return_file(&self, file: ProviderFile) {
        let excess = {
            let mut cache = self
                .cache
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if cache.idle_files.len() < MAX_IDLE_FILES {
                cache.idle_files.push(file);
                None
            } else {
                Some(file)
            }
        };
        drop(excess);
    }

    /// Collect any `ServedDir` mounts transitively referenced by `digests`.
    pub(super) fn dir_mounts(&self, digests: &[[u8; 32]]) -> Vec<format::DirMount> {
        let mut mounts = Vec::new();
        let mut seen = BTreeSet::new();
        let mut stack: Vec<[u8; 32]> = digests.iter().rev().copied().collect();
        while let Some(digest) = stack.pop() {
            if !seen.insert(digest) {
                continue;
            }
            let Ok((format::BlobKind::SharedPayload, body)) = self.get(&digest) else {
                continue;
            };
            let Ok(payload) = format::SharedPayload::decode(&body) else {
                continue;
            };
            mounts.extend(payload.value.dir_mounts());
            for nested in payload.value.shared_digests().into_iter().rev() {
                stack.push(nested);
            }
        }
        mounts
    }
}

impl Drop for BlobStore {
    fn drop(&mut self) {
        let files = self
            .cache
            .lock()
            .map(|mut cache| std::mem::take(&mut cache.idle_files))
            .unwrap_or_default();
        for mut file in files {
            let _ = file.close();
        }
    }
}
