use crate::host::linux::perf::{self, PerfSettings, Ring};
use crate::profile::Result;
use crate::record::CPU_CLOCK;
use std::collections::VecDeque;

const MAX_RECORD: usize = 1 << 16;
const CONTROL: usize = 64 << 10;

pub(crate) struct RawPerfRecord {
    pub(crate) time: u64,
    pub(crate) kind: u32,
    pub(crate) misc: u16,
    pub(crate) lifetime: bool,
    pub(crate) payload: Vec<u8>,
}

#[derive(Clone, Copy)]
struct Entry {
    time: u64,
    offset: usize,
    len: usize,
    kind: u32,
    misc: u16,
    lifetime: bool,
}

struct History {
    samples: VecDeque<u8>,
    slots: VecDeque<Entry>,
    sideband: Vec<u8>,
    changes: Vec<Entry>,
    evicted: u64,
    evicted_until: u64,
}

fn reserved<T>(count: usize) -> Result<Vec<T>> {
    let mut v = Vec::new();
    v.try_reserve_exact(count)?;
    Ok(v)
}

impl History {
    fn new(bytes: usize) -> Result<Self> {
        let index = bytes / 8 / (2 * size_of::<Entry>());
        let sideband = bytes / 8;
        let samples = bytes - sideband - index * 2 * size_of::<Entry>();
        if samples < MAX_RECORD || sideband < MAX_RECORD {
            return Err("rolling CPU history requires more host.prof.recorder_bytes".into());
        }
        let history = Self {
            samples: reserved(samples)?.into(),
            slots: reserved(index / 2)?.into(),
            sideband: reserved(sideband)?,
            changes: reserved(index - index / 2)?,
            evicted: 0,
            evicted_until: 0,
        };
        let held = history.samples.capacity()
            + history.sideband.capacity()
            + (history.slots.capacity() + history.changes.capacity()) * size_of::<Entry>();
        if held > bytes {
            return Err("rolling CPU storage exceeds budget".into());
        }
        Ok(history)
    }

    fn push(&mut self, kind: u32, misc: u16, payload: &[u8], lifetime: bool) -> Result<()> {
        if !matches!(kind, 1 | 2 | 3 | 4 | 7 | 9 | 10) {
            return Ok(());
        }
        let sample = kind == 9;
        let stamp = if sample {
            16
        } else {
            payload.len().checked_sub(16).ok_or("short perf trailer")?
        };
        let time = u64::from_ne_bytes(
            payload
                .get(stamp..stamp + 8)
                .ok_or("missing perf timestamp")?
                .try_into()?,
        );
        let len = payload.len();
        if sample {
            if len > self.samples.capacity() {
                return Err("perf sample exceeds rolling CPU history".into());
            }
            while self.slots.len() == self.slots.capacity()
                || self.samples.capacity() - self.samples.len() < len
            {
                let old = self.slots.pop_front().ok_or("empty CPU history")?;
                self.samples.drain(..old.len);
                self.evicted += 1;
                self.evicted_until = self.evicted_until.max(old.time);
            }
            self.slots.push_back(Entry {
                time,
                kind,
                misc,
                lifetime,
                len,
                offset: 0,
            });
            self.samples.extend(payload);
        } else {
            // Never interpret newer samples using a stale mapping or recycled tid.
            if self.changes.len() == self.changes.capacity()
                || self.sideband.capacity() - self.sideband.len() < len
            {
                return Err("rolling CPU mapping/thread history exhausted".into());
            }
            self.changes.push(Entry {
                time,
                kind,
                misc,
                lifetime,
                len,
                offset: self.sideband.len(),
            });
            self.sideband.extend_from_slice(payload);
        }
        Ok(())
    }

    fn copy_from(&mut self, live: &Self) {
        self.samples.clear();
        self.samples.extend(live.samples.iter().copied());
        self.slots.clear();
        self.slots.extend(live.slots.iter().copied());
        self.sideband.clear();
        self.sideband.extend_from_slice(&live.sideband);
        self.changes.clear();
        self.changes.extend_from_slice(&live.changes);
        self.evicted = live.evicted;
        self.evicted_until = live.evicted_until;
    }

    fn export_records(&mut self) -> Vec<RawPerfRecord> {
        let samples = self.samples.make_contiguous();
        let mut out = Vec::with_capacity(self.changes.len() + self.slots.len());
        for entry in &self.changes {
            out.push(RawPerfRecord {
                time: entry.time,
                kind: entry.kind,
                misc: entry.misc,
                lifetime: entry.lifetime,
                payload: self.sideband[entry.offset..entry.offset + entry.len].to_vec(),
            });
        }
        let mut offset = 0;
        for entry in &self.slots {
            out.push(RawPerfRecord {
                time: entry.time,
                kind: entry.kind,
                misc: entry.misc,
                lifetime: entry.lifetime,
                payload: samples[offset..offset + entry.len].to_vec(),
            });
            offset += entry.len;
        }
        out
    }
}

pub(super) struct Producer {
    cpus: Vec<i32>,
    rings: Vec<Ring>,
    stack_bytes: u32,
    scratch: Vec<u8>,
    history: History,
    pinned: History,
    failure: Option<String>,
}

impl Producer {
    pub(super) fn new(bytes: usize, stack_bytes: Option<u32>) -> Result<Self> {
        let cpus = perf::online_cpus()?;
        let rings = reserved::<Ring>(cpus.len() * 2)?;
        let scratch = reserved::<u8>(MAX_RECORD)?;
        let fixed = CONTROL
            + cpus.capacity() * size_of::<i32>()
            + rings.capacity() * size_of::<Ring>()
            + cpus.len() * (Ring::mapped_bytes(false)? + Ring::mapped_bytes(true)?)
            + scratch.capacity();
        let history_bytes = bytes.saturating_sub(fixed) / 2;
        Ok(Self {
            cpus,
            rings,
            stack_bytes: stack_bytes.unwrap_or(perf::STACK_BYTES),
            scratch,
            history: History::new(history_bytes)?,
            pinned: History::new(history_bytes)?,
            failure: None,
        })
    }

    pub(super) fn arm(&mut self, pid: u32, freq: u64) -> Result<()> {
        for &cpu in &self.cpus {
            self.rings.push(
                Ring::open(
                    pid as i32,
                    cpu,
                    CPU_CLOCK,
                    Some(PerfSettings {
                        freq,
                        stack_bytes: self.stack_bytes,
                        kernel: false,
                        sideband: false,
                        enable_on_exec: true,
                    }),
                )
                .map_err(|error| perf::open_error(error, CPU_CLOCK))?,
            );
            self.rings.push(
                Ring::open(pid as i32, cpu, perf::TRACKING, None)
                    .map_err(|error| perf::open_error(error, perf::TRACKING))?,
            );
        }
        Ok(())
    }

    fn drain(&mut self) -> Result<()> {
        for (i, ring) in self.rings.iter_mut().enumerate() {
            ring.visit(&mut self.scratch, |kind, misc, payload| {
                self.history.push(kind, misc, payload, i % 2 == 1)
            })?;
        }
        Ok(())
    }

    pub(super) fn poll(&mut self) {
        if let Err(error) = self.drain() {
            self.failure = Some(error.to_string());
            self.rings.clear();
        }
    }

    pub(super) fn pin(&mut self) -> String {
        self.pinned.copy_from(&self.history);
        self.failure.clone().unwrap_or_default()
    }

    pub(super) fn export_pinned(&mut self) -> (u64, u64, Vec<RawPerfRecord>) {
        (
            self.pinned.evicted,
            self.pinned.evicted_until,
            self.pinned.export_records(),
        )
    }
}
