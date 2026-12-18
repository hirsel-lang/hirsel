//! A single writer publishes each chunk and its successor together. Only
//! a writer about to lap its reader needs another slot in the ring.
use super::*;
use std::cell::UnsafeCell;
use std::mem::MaybeUninit;

pub struct Chunk {
    pub(super) data: UnsafeCell<Box<[MaybeUninit<u8>]>>,
    /// Zero gives the producer custody. Publishing a length passes custody to
    /// the drain thread until it has copied the prefix and reset the length.
    pub(super) len: AtomicUsize,
    next: AtomicUsize,
}

// SAFETY: after publishing len the one producer leaves the bytes untouched
// until the one consumer hands them back with a release store of zero.
unsafe impl Sync for Chunk {}

impl Chunk {
    fn new(bytes: usize, next: usize) -> Result<Self, std::collections::TryReserveError> {
        let mut data = Vec::new();
        data.try_reserve_exact(bytes)?;
        data.resize_with(bytes, MaybeUninit::uninit);
        Ok(Self {
            data: UnsafeCell::new(data.into_boxed_slice()),
            len: AtomicUsize::new(0),
            next: next.into(),
        })
    }

    pub fn drain(&self, output: &mut impl Write) -> io::Result<bool> {
        Ok(self.consume(output)?.is_some())
    }

    fn consume(&self, output: &mut impl Write) -> io::Result<Option<usize>> {
        let len = self.len.load(Ordering::Acquire);
        if len != 0 {
            // SAFETY: the acquire takes the published prefix before releasing
            // this chunk back to the producer.
            output.write_all(unsafe {
                std::slice::from_raw_parts((&*self.data.get()).as_ptr().cast::<u8>(), len)
            })?;
            // The producer can splice another slot only while it owns this
            // chunk. Read the published successor before returning custody.
            let next = self.next.load(Ordering::Relaxed);
            self.len.store(0, Ordering::Release);
            return Ok(Some(next));
        }
        Ok(None)
    }
}

impl Thread {
    pub(super) fn chunk(&self, index: usize) -> &Chunk {
        if index < 2 {
            return &self.chunks[index];
        }
        #[expect(
            clippy::unwrap_used,
            reason = "a successor is initialized before publication"
        )]
        self.extra[index - 2].get().unwrap()
    }

    pub(super) fn drain(&self, next: &mut usize, output: &mut impl Write) -> io::Result<()> {
        // Bound each pass even when the producer keeps refilling slots.
        for _ in 0..BURST_SLOTS + 2 {
            let Some(index) = self.chunk(*next).consume(output)? else {
                break;
            };
            *next = index;
        }
        Ok(())
    }

    pub fn new(tid: u32, bytes: usize) -> Result<Self, std::collections::TryReserveError> {
        Ok(Self {
            chunks: [Chunk::new(bytes, 1)?, Chunk::new(bytes, 0)?],
            extra: std::array::from_fn(|_| OnceLock::new()),
            dead: AtomicBool::new(false),
            lost: 0.into(),
            memory_emitted: 0.into(),
            tid,
            sequence: 0,
            attempts: 0.into(),
            tail: Default::default(),
        })
    }
}

impl Writer {
    #[cold]
    fn grow(&mut self, next: usize) -> Option<usize> {
        if !self.tasks || self.capacity < RECORD_BYTES || self.added == BURST_SLOTS {
            return None;
        }
        let shared = self.drain.as_ref();
        if let Some(run) = shared {
            if run.memory
                || run
                    .burst_bytes
                    .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |left| {
                        left.checked_sub(self.capacity)
                    })
                    .is_err()
            {
                return None;
            }
        }
        let Ok(extra) = Chunk::new(self.capacity, next) else {
            if let Some(run) = shared {
                run.burst_bytes.fetch_add(self.capacity, Ordering::Relaxed);
            }
            return None;
        };
        let index = 2 + self.added;
        self.thread.extra[self.added].get_or_init(|| extra);
        self.added += 1;
        self.thread
            .chunk(self.index)
            .next
            .store(index, Ordering::Relaxed);
        Some(index)
    }

    pub(super) fn seal(&mut self, continuing: bool) {
        if self.used != 0 {
            let mut next = self.thread.chunk(self.index).next.load(Ordering::Relaxed);
            if continuing && self.thread.chunk(next).len.load(Ordering::Acquire) != 0 {
                next = self.grow(next).unwrap_or(next);
            }
            self.thread
                .chunk(self.index)
                .len
                .store(self.used, Ordering::Release);
            self.used = 0;
            self.index = next;
            if let Some(shared) = &self.drain {
                shared.drain.unpark();
            }
        }
    }
}
