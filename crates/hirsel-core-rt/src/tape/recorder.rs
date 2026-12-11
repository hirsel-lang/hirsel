//! A stream's recorder: frames encode into the block being filled, and a
//! closed block goes to the writer (or the provider file) under the stream's
//! number.
use super::*;
use hirsel_rt_kernel::recording::{C_WORKER_NS, TAPE_COUNTS};

impl Recorder {
    /// Whether the stream still records: its sink is open and it has not stopped.
    pub(super) fn recording(&self) -> bool {
        self.sink.is_some() && self.stopped.is_none()
    }

    /// Emit one content-addressed blob into `BLOB_STREAM` before any referencing
    /// unit block. Returns `false` if the blob stream was truncated/failed.
    pub(super) fn push_blob(
        &mut self,
        digest: [u8; 32],
        kind: format::BlobKind,
        body: &[u8],
    ) -> bool {
        if !self.recording() {
            return false;
        }
        match &self.sink {
            Some(Sink::Writer(stream)) => stream.blob_handle(self.tape_id).push(digest, kind, body),
            Some(Sink::Provider(f)) => {
                if self.provider_blobs.0.contains(&digest) {
                    return true;
                }
                let payloads = format::encode_blob_payloads(digest, kind, body);
                for payload in payloads {
                    let seq = self.provider_blobs.1;
                    self.provider_blobs.1 += 1;
                    let block =
                        format::stream_block(&self.tape_id, 0, format::BLOB_STREAM, seq, &payload);
                    if let Err(error) = f.write(&block) {
                        self.stop(Stopped::Failed {
                            frame: self.written_frames,
                            error,
                        });
                        return false;
                    }
                }
                self.provider_blobs.0.insert(digest);
                true
            }
            None => false,
        }
    }

    /// Stop the stream for `why`. A failure outranks a cut, so the run
    /// reports it; the first failure stays.
    pub(super) fn stop(&mut self, why: Stopped) {
        if !matches!(self.stopped, Some(Stopped::Failed { .. })) {
            self.stopped = Some(why);
        }
    }

    /// Close the sink, stopping the stream if the close fails, and return
    /// the stream's failure, if it has one.
    pub(super) fn finish(&mut self) -> Option<(u64, IoError)> {
        if let Some(Sink::Provider(mut f)) = self.sink.take()
            && let Err(error) = f.close()
        {
            self.stop(Stopped::Failed {
                frame: self.written_frames,
                error,
            });
        }
        match self.stopped {
            Some(Stopped::Failed { frame, error }) => Some((frame, error)),
            Some(Stopped::Truncated) | None => None,
        }
    }

    /// Whether there is an unflushed coalesced `Arrival::PostedRead`.
    pub(super) fn has_pending_posted_read(&self) -> bool {
        self.pending_posted_read.is_some()
    }

    /// Flush any pending coalesced `Arrival::PostedRead` into the stream before
    /// an intervening frame, version/kind change, block close, or unit end.
    pub(super) fn flush_posted_read(&mut self) {
        let Some(pending) = self.pending_posted_read.take() else {
            return;
        };
        let frame = Frame::Take {
            gap: pending.gap,
            point: format::TakePoint::Operation,
            count: pending.count,
            body: format::TakeBody::encode(&format::Arrival::PostedRead(pending.read)),
        };
        let _ = self.frame(&frame);
    }

    /// Keep period-two CHOOSE runs in a REPEAT. Seals fall between frames,
    /// including between a frame and its DATA continuations. Frames encode
    /// straight into the block being filled, after its reserved head.
    pub(super) fn frame(&mut self, f: &Frame) -> Result<(), IoError> {
        if !self.recording() {
            return Ok(());
        }
        self.flush_posted_read();
        if let Frame::Choose { gap, index } = *f {
            self.encoder.count();
            let choose = Some((gap, index));
            if self.chooses[(self.repeat % 2) as usize] == choose {
                self.repeat += 1;
            } else {
                self.flush_repeat();
                put_choose(&mut self.buffer, gap, index);
                self.chooses = [self.chooses[1], choose];
            }
        } else {
            self.flush_repeat();
            self.chooses = [None, None];
            let mut left = match f {
                Frame::Done { out, .. } | Frame::Op { out, .. } => out.payload.len(),
                Frame::HelperEnd { ending, .. } => ending.body().len(),
                Frame::Grant {
                    body: GrantBody::Exec(snapshot),
                    ..
                } => snapshot.len(),
                _ => 0,
            };
            self.room(left);
            let mut rest = Vec::new();
            if self
                .encoder
                .frame_into(f, &mut self.buffer, &mut rest)
                .is_err()
            {
                self.cut("a frame whose bytes would not read back as it");
                return Ok(());
            }
            for data in rest {
                left = left.saturating_sub(PAYLOAD_CHUNK);
                self.frames += 1;
                if self.full() {
                    let _ = self.close_at(0, self.encoder.position() - 1);
                    if !self.recording() {
                        return Ok(());
                    }
                    self.room(left);
                }
                format::put_data(&mut self.buffer, data);
            }
        }
        self.frames += 1;
        if matches!(f, Frame::End { .. } | Frame::HelperEnd { .. }) {
            let _ = self.close(format::END);
        } else if self.full() {
            let _ = self.close(0);
        }
        Ok(())
    }

    pub(super) fn full(&self) -> bool {
        self.buffer.len() - BLOCK_HEAD >= CLOSE_AT || self.frames >= CLOSE_FRAMES
    }

    pub(super) fn empty(&self) -> bool {
        self.buffer.len() == BLOCK_HEAD
    }

    /// Make room for a frame carrying `payload` bytes, as much of it as the
    /// block can take, in one allocation: a recycled block buffer when the
    /// block is empty and the payload is large, else one reservation. A
    /// recorder holds no buffer between blocks (closing hands it off), so an
    /// idle unit's recording costs no block of memory.
    pub(super) fn room(&mut self, payload: usize) {
        let need = payload.min(CLOSE_AT + PAYLOAD_CHUNK) + 64;
        if self.buffer.capacity() - self.buffer.len() >= need {
            return;
        }
        if self.empty() && need > 4096 {
            let spare = writer::spare();
            if spare.capacity() >= BLOCK_HEAD + need {
                self.buffer = Self::fresh(spare);
                return;
            }
        }
        self.buffer.reserve(need);
    }

    /// A block buffer with its head reserved.
    pub(super) fn fresh(mut b: Vec<u8>) -> Vec<u8> {
        b.clear();
        b.resize(BLOCK_HEAD, 0);
        b
    }

    pub(super) fn flush_repeat(&mut self) {
        if self.repeat != 0 {
            put_repeat(&mut self.buffer, self.repeat);
            self.repeat = 0;
            self.chooses = [None, None];
        }
    }

    pub(super) fn close(&mut self, flags: u8) -> Result<(), IoError> {
        self.flush_posted_read();
        self.close_at(flags, self.encoder.position())
    }

    /// The replay position counts a carrier only after its last DATA chunk.
    fn close_at(&mut self, flags: u8, complete: u64) -> Result<(), IoError> {
        if !self.recording() {
            return Ok(());
        }
        self.flush_repeat();
        self.chooses = [None, None];
        self.frames = 0;
        let seq = self.seq;
        self.seq += 1;
        self.encoder.new_block();
        format::seal(&self.tape_id, flags, self.stream, seq, &mut self.buffer);
        TAPE_COUNTS[0].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        TAPE_COUNTS[1].fetch_add(
            self.buffer.len() as u64,
            std::sync::atomic::Ordering::Relaxed,
        );
        let t0 = std::time::Instant::now();
        let block = std::mem::replace(&mut self.buffer, Self::fresh(Vec::new()));
        let stop = match &self.sink {
            Some(Sink::Provider(f)) => match f.write(&block) {
                Ok(()) => {
                    self.written_frames = complete;
                    None
                }
                Err(error) => Some(Stopped::Failed {
                    frame: self.written_frames,
                    error,
                }),
            },
            Some(Sink::Writer(stream)) => {
                if writer::push(stream, block, complete, seq, flags == format::END) {
                    None
                } else {
                    let mut marker = Self::fresh(Vec::new());
                    format::seal(
                        &self.tape_id,
                        format::TRUNCATED,
                        self.stream,
                        seq,
                        &mut marker,
                    );
                    writer::mark(stream, marker);
                    self.buffer = Vec::new();
                    Some(Stopped::Truncated)
                }
            }
            None => None,
        };
        TAPE_COUNTS[C_WORKER_NS].fetch_add(
            t0.elapsed().as_nanos() as u64,
            std::sync::atomic::Ordering::Relaxed,
        );
        let result = match stop {
            Some(Stopped::Failed { error, .. }) => Err(error),
            _ => Ok(()),
        };
        if let Some(why) = stop {
            self.stop(why);
        }
        result
    }
}
