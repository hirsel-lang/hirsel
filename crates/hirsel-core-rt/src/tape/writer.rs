//! Recording blocks leave the workers. A recorder fills a block in memory it
//! owns and, when the block closes, hands the whole buffer to the process's
//! one writer thread, which appends it to the recording's file. A worker
//! never waits for a file write.
//!
//! One ordered path: a recording is one file holding one stream per unit,
//! and each stream's blocks enter the queue in sequence order (one recorder
//! per stream). The single writer takes them in queue order, so each stream
//! holds its blocks in sequence. The writer batches the queued blocks of one
//! file into one `writev`.
//!
//! The queue is bounded at `BOUND` bytes. A block that does not fit is not
//! queued: its stream is truncated there, and no other. The recorder queues
//! a TRUNCATED marker block in that block's place (the marker may exceed the
//! bound by its own few bytes) and records nothing more on that stream.
//! Replay reads the marker as "truncated at" that point, never as a complete
//! recording. A failed file write ends the file's output where it failed,
//! and truncates each stream with a block at or after that point. The
//! program is never stalled or failed by its recording. Every truncation is
//! kept for the launcher's report, one line per stream (`take_cuts`).
//!
//! `flush` waits until every queued block is written. Replay calls it before
//! opening a recording, and a recording launch calls it before the process
//! reports and exits.
use std::collections::{HashSet, VecDeque};
use std::os::fd::{AsRawFd, OwnedFd};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{SyncSender, sync_channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

mod epoch_ring;

use super::IoError;
use hirsel_rt_kernel::recording::TAPE_COUNTS;

/// Queued bytes at most: 128 MiB, or `HIRSEL_TAPE_QUEUE_MB` (0 truncates
/// every recording right after its header block, for testing the policy).
fn bound() -> usize {
    static B: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *B.get_or_init(|| {
        std::env::var("HIRSEL_TAPE_QUEUE_MB")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .map_or(128 << 20, |mb| mb << 20)
    })
}
/// Emptied buffers kept for the next blocks, so a recorder does not map and
/// unmap a fresh block buffer per block.
const SPARE: usize = 64;

/// Content-addressed blob stream state for one tape file (`BLOB_STREAM = u32::MAX`).
/// Lock hierarchy: always acquired BEFORE `QUEUE`, never while holding `QUEUE`.
struct BlobWriter {
    written: HashSet<[u8; 32]>,
    next_seq: u64,
    cut: bool,
}

/// Handle to emit deduplicated `BLOB_STREAM` blocks into one recording file.
#[derive(Clone)]
pub(crate) struct BlobHandle {
    file: Arc<File>,
    tape_id: [u8; 16],
}

impl BlobHandle {
    pub(crate) fn tape_id(&self) -> [u8; 16] {
        self.tape_id
    }

    /// Ensure `(digest, kind, body)` is queued in `BLOB_STREAM` before any
    /// referencing unit block. Returns `true` on write or O(1) dedup hit;
    /// returns `false` if the queue bound or file limit truncated `BLOB_STREAM`.
    pub(crate) fn push(
        &self,
        digest: [u8; 32],
        kind: super::format::BlobKind,
        body: &[u8],
    ) -> bool {
        let mut blobs = self.file.blobs.lock().unwrap_or_else(|e| e.into_inner());
        if blobs.cut {
            return false;
        }
        if blobs.written.contains(&digest) {
            return true;
        }
        let payloads = super::format::encode_blob_payloads(digest, kind, body);
        let mut sealed = Vec::with_capacity(payloads.len());
        let mut total_bytes = 0usize;
        for (i, payload) in payloads.into_iter().enumerate() {
            let mut buf = spare();
            buf.clear();
            buf.resize(super::format::BLOCK_HEAD, 0);
            buf.extend_from_slice(&payload);
            super::format::seal(
                &self.tape_id,
                0,
                super::format::BLOB_STREAM,
                blobs.next_seq + i as u64,
                &mut buf,
            );
            total_bytes += buf.len();
            sealed.push(buf);
        }
        let mut q = lock(&QUEUE);
        let over_queue = q.bytes + total_bytes > bound();
        let reserved = !over_queue && self.file.reserve_blob(total_bytes);
        if !reserved {
            blobs.cut = true;
            if over_queue {
                let mut marker =
                    Vec::with_capacity(super::format::BLOCK_HEAD + super::format::BLOCK_CHECK);
                marker.resize(super::format::BLOCK_HEAD, 0);
                super::format::seal(
                    &self.tape_id,
                    super::format::TRUNCATED,
                    super::format::BLOB_STREAM,
                    blobs.next_seq,
                    &mut marker,
                );
                if self.file.reserve_blob(marker.len()) {
                    enqueue(
                        q,
                        Block {
                            file: self.file.clone(),
                            stream: None,
                            bytes: marker,
                            frames: 0,
                            committed: None,
                        },
                    );
                }
            }
            return false;
        }
        let count = sealed.len() as u64;
        for block in sealed {
            q.bytes += block.len();
            q.jobs.push_back(Block {
                file: self.file.clone(),
                stream: None,
                bytes: block,
                frames: 0,
                committed: None,
            });
        }
        let wake_start = !q.started;
        let wake_sleeping = q.sleeping;
        if wake_sleeping && !wake_start {
            q.sleeping = false;
            WORK.notify_one();
        }
        drop(q);
        if wake_start {
            start();
        }
        blobs.next_seq += count;
        blobs.written.insert(digest);
        true
    }
}

/// Underlying storage for one recording's file: either a direct single-file
/// append descriptor or a bounded epoch-ring spooler (`HIRSEL_RECORD_KEEP_EPOCHS`).
enum Storage {
    Direct(OwnedFd),
    EpochRing(Mutex<epoch_ring::EpochRing>),
}

/// One recording's file, written only by the writer thread.
struct File {
    storage: Storage,
    /// The first failed write, after which nothing more is written.
    failed: Mutex<Option<IoError>>,
    /// Only debug launches have a file limit. The queue lock orders every
    /// reservation, including stream headers, END and emergency markers.
    budget: Option<Budget>,
    blobs: Mutex<BlobWriter>,
}

/// Active bounded epoch-ring recordings awaiting assembly on flush/exit.
static ACTIVE_RINGS: Mutex<Vec<Arc<File>>> = Mutex::new(Vec::new());

impl File {
    /// Called under QUEUE.
    fn reserve_blob(&self, bytes: usize) -> bool {
        let Some(budget) = &self.budget else {
            return true;
        };
        if budget.exhausted.load(Relaxed) {
            return false;
        }
        if let Some(left) = budget.remaining.load(Relaxed).checked_sub(bytes as u64) {
            budget.remaining.store(left, Relaxed);
            true
        } else {
            budget.exhausted.store(true, Relaxed);
            false
        }
    }
}

struct Budget {
    remaining: AtomicU64,
    exhausted: AtomicBool,
}

/// One unit's stream in a recording's file.
pub(crate) struct Stream {
    file: Arc<File>,
    /// The unit's spawn-index path: empty for the root.
    path: Vec<u64>,
    /// Frames in this stream's queued blocks, and in its written blocks.
    queued: AtomicU64,
    next_seq: AtomicU64,
    written: AtomicU64,
    cut: AtomicBool,
}
impl Stream {
    /// The root stream of a recording written to `fd`.
    pub(crate) fn new(fd: OwnedFd, limit: Option<u64>) -> Arc<Self> {
        Self::of(
            Arc::new(File {
                storage: Storage::Direct(fd),
                failed: Mutex::new(None),
                budget: limit.map(|remaining| Budget {
                    remaining: AtomicU64::new(remaining),
                    exhausted: AtomicBool::new(false),
                }),
                blobs: Mutex::new(BlobWriter {
                    written: HashSet::new(),
                    next_seq: 0,
                    cut: false,
                }),
            }),
            Vec::new(),
        )
    }
    /// The root stream of a bounded epoch-ring flight recording (`HIRSEL_RECORD_KEEP_EPOCHS=K`)
    /// spooled in a private staging dir beside `final_path` and atomically assembled on flush/exit.
    pub(crate) fn new_bounded(
        final_path: PathBuf,
        keep_epochs: usize,
        limit: Option<u64>,
    ) -> Result<Arc<Self>, IoError> {
        let ring = epoch_ring::EpochRing::new(final_path, keep_epochs)?;
        let file = Arc::new(File {
            storage: Storage::EpochRing(Mutex::new(ring)),
            failed: Mutex::new(None),
            budget: limit.map(|remaining| Budget {
                remaining: AtomicU64::new(remaining),
                exhausted: AtomicBool::new(false),
            }),
            blobs: Mutex::new(BlobWriter {
                written: HashSet::new(),
                next_seq: 0,
                cut: false,
            }),
        });
        lock(&ACTIVE_RINGS).push(file.clone());
        Ok(Self::of(file, Vec::new()))
    }
    pub(crate) fn blob_handle(&self, tape_id: [u8; 16]) -> BlobHandle {
        BlobHandle {
            file: self.file.clone(),
            tape_id,
        }
    }
    fn of(file: Arc<File>, path: Vec<u64>) -> Arc<Self> {
        Arc::new(Self {
            file,
            path,
            queued: AtomicU64::new(0),
            next_seq: AtomicU64::new(0),
            written: AtomicU64::new(0),
            cut: AtomicBool::new(false),
        })
    }
    /// The stream, in the same file, of this unit's helper with spawn `index`.
    pub(crate) fn helper(&self, index: u64) -> Arc<Self> {
        let mut path = self.path.clone();
        path.push(index);
        Self::of(self.file.clone(), path)
    }
    pub(crate) fn path(&self) -> &[u64] {
        &self.path
    }
    /// Called under QUEUE. A cut is irreversible: don't fill holes with later blocks.
    fn reserve(&self, bytes: usize) -> bool {
        let Some(budget) = &self.file.budget else {
            return true;
        };
        if budget.exhausted.load(Relaxed) {
            return false;
        }
        if let Some(left) = budget.remaining.load(Relaxed).checked_sub(bytes as u64) {
            budget.remaining.store(left, Relaxed);
            true
        } else {
            budget.exhausted.store(true, Relaxed);
            self.cut(self.queued.load(Relaxed), Cut::FileLimit);
            false
        }
    }

    /// Truncate this stream at frame `at`, once: later cuts are its own
    /// marker or the file failing after it, which change nothing.
    fn cut(&self, at: u64, why: Cut) {
        if !self.cut.swap(true, Relaxed) {
            cut(self.path.clone(), at, why);
        }
    }
}

/// Why a stream ends before its unit does.
#[derive(Clone, Copy)]
pub(crate) enum Cut {
    /// Writing its file failed.
    Io(IoError),
    /// The writer's queue was full at its next block.
    Queue,
    /// The debug recording file would exceed its byte limit.
    FileLimit,
    /// Its entry holds what this build does not record (named).
    Entry(&'static str),
}

static CUTS: Mutex<Vec<(Vec<u64>, u64, Cut)>> = Mutex::new(Vec::new());

/// Record that the stream at `path` ends at frame `at`.
pub(crate) fn cut(path: Vec<u64>, at: u64, why: Cut) {
    TAPE_COUNTS[hirsel_rt_kernel::recording::C_TRUNCATED].fetch_add(1, Relaxed);
    lock(&CUTS).push((path, at, why));
}

/// Each truncated stream, once, by spawn-index path compared numerically.
pub(crate) fn take_cuts() -> Vec<(Vec<u64>, u64, Cut)> {
    let mut cuts = std::mem::take(&mut *lock(&CUTS));
    cuts.sort_by(|a, b| a.0.cmp(&b.0));
    cuts
}

/// A unit's name from its spawn-index path: `root`, `root.2.0`.
pub(crate) fn unit_name(path: &[u64]) -> String {
    let mut name = String::from("root");
    for index in path {
        name.push_str(&format!(".{index}"));
    }
    name
}

struct Block {
    file: Arc<File>,
    stream: Option<Arc<Stream>>,
    bytes: Vec<u8>,
    frames: u64,
    committed: Option<SyncSender<()>>,
}

#[derive(Default)]
struct Queue {
    jobs: VecDeque<Block>,
    bytes: usize,
    writing: bool,
    sleeping: bool,
    started: bool,
}
static QUEUE: Mutex<Queue> = Mutex::new(Queue {
    jobs: VecDeque::new(),
    bytes: 0,
    writing: false,
    sleeping: false,
    started: false,
});
static WORK: Condvar = Condvar::new();
static IDLE: Condvar = Condvar::new();
static SPARES: Mutex<Vec<Vec<u8>>> = Mutex::new(Vec::new());

fn lock<T>(m: &'static Mutex<T>) -> MutexGuard<'static, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// An empty buffer for the next block, reusing a written one when it can.
pub(crate) fn spare() -> Vec<u8> {
    lock(&SPARES).pop().unwrap_or_default()
}

/// Queue a closed block. False when it does not fit the bound: the stream
/// is truncated there, and the caller queues its marker with `mark`. A
/// stream's first block (its header) is always queued, so even a stream cut
/// at once reads back as truncated rather than as a damaged file.
pub(crate) fn push(stream: &Arc<Stream>, block: Vec<u8>, frames: u64, seq: u64, end: bool) -> bool {
    let q = lock(&QUEUE);
    if seq != 0 && q.bytes + block.len() > bound() {
        drop(q);
        stream.cut(stream.queued.load(Relaxed), Cut::Queue);
        return false;
    }
    if !stream.reserve(block.len()) {
        return false;
    }
    stream.queued.store(frames, Relaxed);
    stream
        .next_seq
        .store(if end { 0 } else { seq + 1 }, Relaxed);
    enqueue(
        q,
        Block {
            file: stream.file.clone(),
            stream: Some(stream.clone()),
            bytes: block,
            frames,
            committed: None,
        },
    );
    true
}

/// Queue a stream's TRUNCATED marker, past the bound.
pub(crate) fn mark(stream: &Arc<Stream>, marker: Vec<u8>) {
    let q = lock(&QUEUE);
    if !stream.reserve(marker.len()) {
        return;
    }
    enqueue(
        q,
        Block {
            file: stream.file.clone(),
            stream: Some(stream.clone()),
            bytes: marker,
            frames: stream.queued.load(Relaxed),
            committed: None,
        },
    );
}

/// The first missing logical frame once the writer has persisted the cut.
pub(super) fn panic_position(stream: &Arc<Stream>, id: &[u8; 16], number: u32) -> Option<u64> {
    // The panic can interrupt the recorder while it owns the writer queue.
    let q = QUEUE.try_lock().ok()?;
    let seq = stream.next_seq.load(Relaxed);
    if seq == 0 || stream.cut.swap(true, Relaxed) {
        return None;
    }
    let frames = stream.queued.load(Relaxed);
    let marker = super::format::stream_block(id, super::format::TRUNCATED, number, seq, &[]);
    if !stream.reserve(marker.len()) {
        return None;
    }
    let (committed, receipt) = sync_channel(1);
    enqueue(
        q,
        Block {
            file: stream.file.clone(),
            stream: Some(stream.clone()),
            bytes: marker,
            frames,
            committed: Some(committed),
        },
    );
    receipt.recv().ok()?;
    Some(frames + 1)
}

/// Start the writer thread, once. A recording launch calls it on the host
/// stack; a block queued before that starts it from its task.
pub(crate) fn start() {
    let mut q = lock(&QUEUE);
    if !q.started {
        q.started = true;
        // The writer's stack holds only its batch descriptors.
        let spawned = std::thread::Builder::new()
            .name("hirsel-tape".into())
            .stack_size(256 << 10)
            .spawn(run);
        if spawned.is_err() {
            hirsel_rt_kernel::run_stop::stop_static(b"TapeWriter");
        }
    }
}

fn enqueue(mut q: MutexGuard<'static, Queue>, block: Block) {
    q.bytes += block.bytes.len();
    q.jobs.push_back(block);
    if !q.started {
        drop(q);
        start();
    } else if q.sleeping {
        q.sleeping = false;
        WORK.notify_one();
    }
}

/// Wait until every queued block is written (or its file failed), and assemble
/// any bounded epoch-ring recording whose root stream has ended.
#[unsafe(export_name = "hirsel_rt_recording_flush")]
pub(crate) fn flush() {
    drain_queue();
    finalize_rings(false);
}

/// Wait until every queued block is written and atomically assemble every
/// active bounded epoch-ring recording (even if stopped before root END).
pub(crate) fn flush_and_finalize() {
    drain_queue();
    finalize_rings(true);
}

fn drain_queue() {
    let mut q = lock(&QUEUE);
    while !q.jobs.is_empty() || q.writing {
        q = IDLE.wait(q).unwrap_or_else(|e| e.into_inner());
    }
}

fn finalize_rings(force_all: bool) {
    let to_assemble = {
        let mut rings = lock(&ACTIVE_RINGS);
        let mut ready = Vec::new();
        let mut keep = Vec::new();
        for file in rings.drain(..) {
            let should = if let Storage::EpochRing(ref ring) = file.storage {
                let guard = ring.lock().unwrap_or_else(|e| e.into_inner());
                !guard.is_assembled() && (force_all || guard.is_root_ended())
            } else {
                false
            };
            if should {
                ready.push(file);
            } else if let Storage::EpochRing(ref ring) = file.storage
                && !ring
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .is_assembled()
            {
                keep.push(file);
            }
        }
        *rings = keep;
        ready
    };
    for file in to_assemble {
        if let Storage::EpochRing(ref ring) = file.storage {
            let mut guard = ring.lock().unwrap_or_else(|e| e.into_inner());
            if let Err(err) = guard.assemble() {
                cut(Vec::new(), 0, Cut::Io(err));
            }
        }
    }
}

fn run() {
    // The writer shares the workers' CPUs; at idle priority it only takes
    // time they leave, so it never preempts a worker. Best effort: if the
    // policy is refused it runs at normal priority.
    hirsel_rt_kernel::host::sys::background_thread();
    let mut batch = VecDeque::new();
    loop {
        {
            let mut q = lock(&QUEUE);
            while q.jobs.is_empty() {
                q.writing = false;
                IDLE.notify_all();
                q.sleeping = true;
                q = WORK.wait(q).unwrap_or_else(|e| e.into_inner());
            }
            q.writing = true;
            std::mem::swap(&mut q.jobs, &mut batch);
        }
        let t0 = std::time::Instant::now();
        let mut done = 0usize;
        while !batch.is_empty() {
            done += write_run(&mut batch);
        }
        TAPE_COUNTS[hirsel_rt_kernel::recording::C_WRITER_NS]
            .fetch_add(t0.elapsed().as_nanos() as u64, Relaxed);
        lock(&QUEUE).bytes -= done;
    }
}

/// Write the leading run of blocks that share one file with one `writev`
/// (or as few as it takes), then recycle their buffers. Returns their bytes.
fn write_run(batch: &mut VecDeque<Block>) -> usize {
    const MAX_IOV: usize = 64;
    let file = batch[0].file.clone();
    let n = batch
        .iter()
        .take(MAX_IOV)
        .take_while(|block| Arc::ptr_eq(&block.file, &file))
        .count();
    let run: Vec<_> = batch.drain(..n).collect();
    let total = run.iter().map(|block| block.bytes.len()).sum();
    let mut failed = lock_file(&file);
    let written = match *failed {
        Some(_) => 0,
        None => {
            let write_res = match &file.storage {
                Storage::Direct(fd) => write_all(fd.as_raw_fd(), &run),
                Storage::EpochRing(ring) => ring
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .write_blocks(&run),
            };
            match write_res {
                Ok(()) => run.len(),
                Err((written, error)) => {
                    *failed = Some(error);
                    TAPE_COUNTS[hirsel_rt_kernel::recording::C_WRITE_FAILED].fetch_add(1, Relaxed);
                    written
                }
            }
        }
    };
    for block in &run[..written] {
        if let Some(stream) = &block.stream {
            stream.written.store(block.frames, Relaxed);
        }
        if let Some(receipt) = &block.committed {
            let _ = receipt.send(());
        }
    }
    if let Some(error) = *failed {
        for block in &run[written..] {
            if let Some(stream) = &block.stream {
                stream.cut(stream.written.load(Relaxed), Cut::Io(error));
            }
        }
    }
    drop(failed);
    TAPE_COUNTS[hirsel_rt_kernel::recording::C_WRITER_CALLS].fetch_add(1, Relaxed);
    let mut spares = lock(&SPARES);
    for Block { bytes: mut b, .. } in run {
        if spares.len() < SPARE && b.capacity() <= 4 * super::format::CLOSE_AT {
            b.clear();
            spares.push(b);
        }
    }
    total
}

fn lock_file(file: &File) -> MutexGuard<'_, Option<IoError>> {
    file.failed.lock().unwrap_or_else(|e| e.into_inner())
}

fn write_all(fd: i32, blocks: &[Block]) -> Result<(), (usize, IoError)> {
    let mut iov: Vec<libc::iovec> = blocks
        .iter()
        .map(|block| &block.bytes)
        .map(|b| libc::iovec {
            iov_base: b.as_ptr().cast_mut().cast(),
            iov_len: b.len(),
        })
        .collect();
    let mut at = 0;
    while at < iov.len() {
        // SAFETY: each iovec names live, readable bytes of `bufs`.
        let n = unsafe { libc::writev(fd, iov[at..].as_ptr(), (iov.len() - at) as i32) };
        if n < 0 {
            let code = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
            if code == libc::EINTR {
                continue;
            }
            return Err((
                at,
                IoError {
                    tag: 5,
                    code: code as u32,
                },
            ));
        }
        if n == 0 {
            return Err((
                at,
                IoError {
                    tag: 5,
                    code: libc::EIO as u32,
                },
            ));
        }
        let mut n = n as usize;
        while at < iov.len() && n >= iov[at].iov_len {
            n -= iov[at].iov_len;
            at += 1;
        }
        if n > 0 {
            // SAFETY: advancing within the same buffer.
            iov[at].iov_base = unsafe { iov[at].iov_base.cast::<u8>().add(n).cast() };
            iov[at].iov_len -= n;
        }
    }
    Ok(())
}
