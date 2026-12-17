use super::*;
use crate::prof_sampler::Sampler;

const CONTROL: usize = 64 * 1024;
const MAP_BYTES: usize = 8192;

struct Sample {
    time: u64,
    len: usize,
    words: [u64; Stack::DEPTH + 3],
}

pub(super) struct Cpu {
    history: Vec<Sample>,
    next: usize,
    gaps: Gaps,
    image: Vec<u8>,
    start: u64,
    interval: u64,
    last: u64,
    tid: u32,
    stack: Stack,
}

impl Cpu {
    pub(super) fn capacity(bytes: usize) -> io::Result<(usize, usize)> {
        let wire = HEADER_BYTES + (Stack::DEPTH + 3) * 8;
        let count = bytes.saturating_sub(CONTROL) / (size_of::<Sample>() + wire);
        if count == 0 {
            return Err(io::Error::other("insufficient CPU recording space"));
        }
        Ok((count, count * wire + MAP_BYTES + FIXED_WIRE))
    }

    pub(super) fn new(bytes: usize, hz: u64) -> io::Result<Self> {
        let (count, _) = Self::capacity(bytes)?;
        let mut image = reserved(MAP_BYTES)?;
        if let Some(mapping) = crate::host::ROLLING_CPU_IMAGE {
            mapping(&mut image);
        }
        let start = now_ns();
        let history = reserved(count)?;
        if history.capacity() != count || image.capacity() > MAP_BYTES {
            return Err(io::Error::other("rolling CPU history exceeds budget"));
        }
        Ok(Self {
            history,
            next: 0,
            gaps: Default::default(),
            image,
            start,
            interval: 1_000_000_000 / hz,
            last: start,
            tid: 0,
            stack: Stack {
                tid: 0,
                len: 0,
                truncated: false,
                pcs: [0; Stack::DEPTH],
            },
        })
    }

    pub(super) fn open(&mut self) -> Option<Box<dyn Sampler>> {
        self.tid = crate::host::sys::thread_id() as u32;
        if self.image.is_empty() {
            return None;
        }
        match sampler() {
            Ok(host) => Some(host),
            Err(_) => {
                self.image.clear();
                None
            }
        }
    }

    pub(super) fn deadline(&self) -> u64 {
        self.last.saturating_add(self.interval)
    }

    pub(super) fn round(&mut self, host: &mut dyn Sampler) {
        let now = now_ns();
        if now < self.deadline() {
            return;
        }
        let period = now - self.last;
        self.last = now;
        self.tid = crate::host::sys::thread_id() as u32;
        let missed = host.round(&mut self.stack, &mut |stack| {
            let time = now_ns();
            if stack.len == 0 || stack.tid == 0 || u32::try_from(stack.tid).is_err() {
                self.gaps.add(Kind::CpuSample, GapCause::Omitted, time);
                return;
            }
            let mut sample = Sample {
                time,
                len: stack.len + 3,
                words: [0; Stack::DEPTH + 3],
            };
            sample.words[..3].copy_from_slice(&[stack.tid, period, u64::from(stack.truncated)]);
            sample.words[3..sample.len].copy_from_slice(&stack.pcs[..stack.len]);
            if self.history.len() == self.history.capacity() {
                let old = std::mem::replace(&mut self.history[self.next], sample);
                self.gaps.add(Kind::CpuSample, GapCause::Evicted, old.time);
                self.next = (self.next + 1) % self.history.len();
            } else {
                self.history.push(sample);
            }
        });
        if missed > 0 {
            merge(
                &mut self.gaps.windows[GapCause::Lost as usize - 1][category(Kind::CpuSample)],
                [missed, now, now_ns()],
            );
        }
    }

    pub(super) fn write(&self, output: &mut impl Write, retired: bool) -> io::Result<()> {
        let life = Life {
            tid: self.tid,
            sequence: 0,
            retired,
        };
        let mapped = !self.image.is_empty();
        if mapped {
            output.write_all(&header(
                self.start,
                self.tid,
                Kind::Mapping as u16,
                0,
                self.image.len() as u32,
                0,
            ))?;
            output.write_all(&self.image)?;
        }
        for sample in self.history[self.next..]
            .iter()
            .chain(&self.history[..self.next])
        {
            write_words(
                output,
                self.tid,
                0,
                sample.time,
                Kind::CpuSample,
                &sample.words[..sample.len],
            )?;
        }
        evidence(
            output,
            life,
            &self.gaps,
            self.history.len() as u64 + u64::from(mapped),
            now_ns(),
        )
    }
}
