//! Keep returning sealed chunks to workers while a file write is blocked.
use super::*;
use std::sync::mpsc::{self, Receiver, SyncSender};

const BLOCK: usize = 1024 * 1024;

struct Block {
    bytes: Vec<u8>,
    budget: Arc<AtomicUsize>,
}

impl Block {
    fn claim(budget: &Arc<AtomicUsize>) -> io::Result<Option<Self>> {
        if budget
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
                n.checked_sub(BLOCK)
            })
            .is_err()
        {
            return Ok(None);
        }
        let mut block = Self {
            bytes: Vec::new(),
            budget: budget.clone(),
        };
        block
            .bytes
            .try_reserve_exact(BLOCK)
            .map_err(io::Error::other)?;
        Ok(Some(block))
    }
}

impl Drop for Block {
    fn drop(&mut self) {
        drop(std::mem::take(&mut self.bytes));
        self.budget.fetch_add(BLOCK, Ordering::Relaxed);
    }
}

pub(super) struct Collector {
    budget: Arc<AtomicUsize>,
    current: Option<Block>,
    ready: SyncSender<Block>,
    recycled: Receiver<Block>,
}

pub(super) struct Sink {
    ready: Receiver<Block>,
    recycled: SyncSender<Block>,
}

pub(super) fn channel(budget: &Arc<AtomicUsize>) -> io::Result<(Collector, Sink)> {
    // Claim one before worker registration so waiting for a recycled block
    // always has a corresponding owner, even at full ring pressure.
    let first = Block::claim(budget)?.ok_or(io::ErrorKind::OutOfMemory)?;
    let (send, ready) = mpsc::sync_channel(MAX_CHUNK_BYTES / BLOCK);
    let (recycled, receive) = mpsc::sync_channel(2);
    Ok((
        Collector {
            budget: budget.clone(),
            current: Some(first),
            ready: send,
            recycled: receive,
        },
        Sink { ready, recycled },
    ))
}

impl Collector {
    fn acquire(&self) -> io::Result<Block> {
        if let Ok(block) = self.recycled.try_recv() {
            return Ok(block);
        }
        if let Ok(Some(block)) = Block::claim(&self.budget) {
            return Ok(block);
        }
        self.recycled
            .recv()
            .map_err(|_| io::ErrorKind::BrokenPipe.into())
    }
}

impl Write for Collector {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let mut block = match self.current.take() {
            Some(block) => block,
            None => self.acquire()?,
        };
        let n = data.len().min(BLOCK - block.bytes.len());
        block.bytes.extend_from_slice(&data[..n]);
        let full = block.bytes.len() == BLOCK;
        self.current = Some(block);
        if full {
            self.flush()?;
        }
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        if let Some(block) = self.current.take() {
            self.ready
                .send(block)
                .map_err(|_| io::ErrorKind::BrokenPipe)?;
        }
        Ok(())
    }
}

impl Sink {
    pub(super) fn finish(self, mut output: impl Write) -> io::Result<()> {
        for mut block in self.ready {
            output.write_all(&block.bytes)?;
            block.bytes.clear();
            let _ = self.recycled.try_send(block);
        }
        output.flush()
    }
}

struct StreamFile {
    file: BufWriter<File>,
    written: i64,
}

impl Write for StreamFile {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.file.write_all(data)?;
        let block = BLOCK as i64;
        if data.len() == BLOCK {
            crate::host::sys::stream_writeback(self.file.get_ref(), self.written, block);
        }
        self.written += data.len() as i64;
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

pub(super) fn start(
    shared: Arc<Shared>,
    output: BufWriter<File>,
    rss_ns: u64,
) -> io::Result<JoinHandle<io::Result<()>>> {
    let reader = thread::Builder::new().name("hirsel-profile".into());
    if !shared.tasks || shared.memory {
        return reader.spawn(move || drain(&shared, output, rss_ns));
    }
    let (collector, sink) = channel(&shared.burst_bytes)?;
    let file = StreamFile {
        file: output,
        written: 0,
    };
    reader.spawn(move || {
        thread::scope(|scope| {
            let writer = thread::Builder::new()
                .name("hirsel-profile-file".into())
                .spawn_scoped(scope, move || sink.finish(file))?;
            let result = drain(&shared, collector, rss_ns);
            #[expect(clippy::disallowed_methods, reason = "report a stopped file writer")]
            let written = writer
                .join()
                .map_err(|_| io::Error::other("profile file writer stopped"))?;
            written.and(result)
        })
    })
}
