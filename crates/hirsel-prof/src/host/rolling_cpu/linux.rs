use crate::host::linux::perf::{self, PerfSettings, Ring};
use crate::import::Import;
use crate::profile::Result;
use crate::record::{CPU_CLOCK, Kind};
use std::collections::VecDeque;

const MAX_RECORD: usize = 1 << 16;
const CONTROL: usize = 64 << 10;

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
    order: Vec<Entry>,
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
            order: reserved(index)?,
            evicted: 0,
            evicted_until: 0,
        };
        let held = history.samples.capacity()
            + history.sideband.capacity()
            + (history.slots.capacity() + history.changes.capacity() + history.order.capacity())
                * size_of::<Entry>();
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

    fn store(&mut self, import: &mut Import<'_>, cut: u64) -> Result<u64> {
        let mut lifetime_lost = 0u64;
        self.order.clear();
        self.order.extend(self.changes.iter().copied());
        let mut offset = 0;
        for entry in &self.slots {
            self.order.push(Entry { offset, ..*entry });
            offset += entry.len;
        }
        self.order
            .sort_unstable_by_key(|e| (e.time, e.kind == 9, e.offset));
        let samples = self.samples.make_contiguous();
        for entry in self.order.iter().take_while(|e| e.time <= cut) {
            let bytes = if entry.kind == 9 {
                &samples[..]
            } else {
                &self.sideband[..]
            };
            if let Some(record) = perf::decode(
                entry.kind,
                entry.misc,
                &bytes[entry.offset..entry.offset + entry.len],
                CPU_CLOCK,
            )? {
                if let Kind::Lost(n) = record.kind
                    && entry.lifetime
                {
                    lifetime_lost = lifetime_lost
                        .checked_add(n)
                        .ok_or("lifetime losses exceed u64")?;
                    import.close(record.time)?;
                    continue;
                }
                import.record(record)?;
            }
        }
        Ok(lifetime_lost)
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

    pub(super) fn store(&mut self, import: &mut Import<'_>, cut: u64) -> Result<(u64, u64, u64)> {
        let lost = self.pinned.store(import, cut)?;
        Ok((self.pinned.evicted, self.pinned.evicted_until, lost))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capture::{Provenance, SymbolSource};
    use crate::{ProfileWriter, SourceRoots};
    use std::fs::File;

    #[test]
    fn retained_records_replay_tid_reuse_replacement_and_loss_in_clock_order() {
        let dir = tempfile::tempdir().unwrap();
        let writer = ProfileWriter::create(&dir.path().join("cut")).unwrap();
        let db = writer.connection();
        let exe = std::env::current_exe().unwrap();
        let provenance = Provenance::load(&exe, &mut File::open(&exe).unwrap(), |_, _| {
            Ok(SymbolSource::OffsetsOnly)
        })
        .unwrap();
        let mut import = Import::new(
            db,
            2,
            SourceRoots::default(),
            provenance.main,
            provenance.identity,
        );
        let mut history = History::new(1 << 19).unwrap();
        let pair = (8u64 << 32) | 2;
        let mut push = |kind, values: &[u64]| {
            history
                .push(
                    kind,
                    2,
                    &values
                        .iter()
                        .flat_map(|x| x.to_ne_bytes())
                        .collect::<Vec<_>>(),
                    kind != 9,
                )
                .unwrap()
        };
        for t in 0..2000 {
            push(9, &[0x1100, pair, t, 0, 9, 0, 0, 0]);
        }
        push(9, &[0x1100, pair, 2010, 0, 17, 0, 0, 0]);
        push(9, &[0x1100, pair, 2040, 0, 19, 0, 0, 0]);
        push(9, &[0x1100, pair, 2060, 0, 23, 0, 0, 0]);
        push(9, &[0x1100, pair, 2100, 0, 29, 0, 0, 0]);
        push(1, &[pair, 0x1000, 0x1000, 0, 65, pair, 2000, 0]);
        push(4, &[2, 8, 2020, pair, 2020, 0]);
        push(7, &[2, 8, 2030, pair, 2030, 0]);
        push(1, &[pair, 0x1000, 0x1000, 0, 66, pair, 2035, 0]);
        push(2, &[0, 7, pair, 2050, 0]);
        assert!(history.evicted > 0);
        let mut pinned = History::new(1 << 19).unwrap();
        pinned.copy_from(&history);
        for _ in 0..2000 {
            history.push(9, 2, &[0; 64], false).unwrap();
        }
        let lost = [0u64, 3, pair, 2038, 0]
            .into_iter()
            .flat_map(u64::to_ne_bytes)
            .collect::<Vec<_>>();
        pinned.push(2, 2, &lost, false).unwrap();
        assert_eq!(pinned.store(&mut import, 2090).unwrap(), 7);
        import.close(2090).unwrap();
        assert_eq!(import.samples_lost, 3);
        let rows=db.prepare(
            "SELECT s.period,t.start_ns,t.end_ns,m.path FROM cpu_sample s JOIN thread t ON t.id=s.thread_id
             JOIN callsite c ON c.id=s.callsite_id JOIN frame f ON f.id=c.frame_id LEFT JOIN mapping m ON m.id=f.mapping_id
             WHERE s.ts_ns>=2000 ORDER BY s.ts_ns"
        ).unwrap().query_map([],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,i64>(1)?,r.get::<_,i64>(2)?,r.get::<_,Option<String>>(3)?))).unwrap().collect::<rusqlite::Result<Vec<_>>>().unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(
            (rows[0].0, rows[0].2, rows[0].3.as_deref()),
            (17, 2020, Some("A"))
        );
        assert_eq!(rows[1], (19, 2030, 2050, Some("B".into())));
        assert_eq!(rows[2], (23, 2060, 2090, None));
        assert!(history.push(9, 2, &[], false).is_err());
    }
}
