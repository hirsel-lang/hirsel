use std::collections::BTreeMap;
use std::fs;
use std::io;

use super::{Event, Kind, Record, Ring};
use crate::profile::Result;
use crate::query::unsigned;
use serde_json::json;

pub(super) const BASE_PAGES: usize = 64;
const MAX_DATA: usize = 4 << 20;
const MAX_GROUP: usize = 64 << 20;

pub(super) fn page_size() -> io::Result<usize> {
    // SAFETY: sysconf has no pointer argument.
    let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    usize::try_from(page)
        .ok()
        .filter(|n| n.is_power_of_two() && (4096..=65536).contains(n))
        .ok_or_else(|| io::Error::other(format!("unsupported perf page size {page}")))
}

fn limit(resource: libc::__rlimit_resource_t) -> u64 {
    let mut value = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: getrlimit fills a writable rlimit on success.
    if unsafe { libc::getrlimit(resource, &mut value) } == 0 {
        value.rlim_cur
    } else {
        0
    }
}

fn memory_budget() -> u64 {
    let mut available = limit(libc::RLIMIT_AS).min(limit(libc::RLIMIT_DATA));
    if let Ok(info) = fs::read_to_string("/proc/meminfo")
        && let Some(kb) = info.lines().find_map(|line| {
            line.strip_prefix("MemAvailable:")?
                .split_whitespace()
                .next()?
                .parse::<u64>()
                .ok()
        })
    {
        available = available.min(kb.saturating_mul(1024));
    }
    if let (Ok(mounts), Ok(membership)) = (
        fs::read_to_string("/proc/self/mountinfo"),
        fs::read_to_string("/proc/self/cgroup"),
    ) && let Ok(group) = hirsel_core_ids::cgroup::resolve_mounted(&mounts, &membership)
    {
        for dir in group.ancestors() {
            let read = |file: &str| {
                fs::read_to_string(dir.join(file))
                    .ok()?
                    .trim()
                    .parse::<u64>()
                    .ok()
            };
            if let Some(max) = read("memory.max") {
                available =
                    available.min(max.saturating_sub(read("memory.current").unwrap_or(max)));
            }
        }
    }
    available / 8
}

#[derive(Clone, Copy)]
pub(in crate::host::linux) struct Plan {
    pub(super) pages: usize,
    target: usize,
    budget: u64,
    reason: Option<&'static str>,
}

impl Plan {
    pub(in crate::host::linux) fn sampling(
        cpus: usize,
        events: usize,
        freq: u64,
        stack: u32,
        launch: bool,
    ) -> io::Result<Self> {
        let page = page_size()?;
        let rings = cpus
            .checked_mul(events)
            .ok_or_else(|| io::Error::other("perf ring count overflow"))?;
        let allowance = fs::read_to_string("/proc/sys/kernel/perf_event_mlock_kb")
            .ok()
            .and_then(|v| v.trim().parse::<u64>().ok())
            .unwrap_or_default()
            .saturating_mul(1024)
            .saturating_mul(cpus as u64);
        let locked = limit(libc::RLIMIT_MEMLOCK).saturating_add(allowance);
        // Attach can add a ring for every remaining descriptor after sampling
        // starts. Existing live mappings cannot then be shrunk without a gap.
        let reserve = if launch {
            rings
        } else {
            rings.max(limit(libc::RLIMIT_NOFILE) as usize)
        };
        let mut plan = Self::size(page, reserve, freq, stack, memory_budget(), locked)?;
        if !launch && plan.pages * page < plan.target {
            plan.reason = Some("dynamic attach");
        }
        Ok(plan)
    }

    fn size(
        page: usize,
        rings: usize,
        freq: u64,
        stack: u32,
        memory: u64,
        locked: u64,
    ) -> io::Result<Self> {
        if rings == 0 {
            return Err(io::Error::other("no perf rings"));
        }
        // Allow 30 ms of samples, with room for an initial burst even at low
        // rates. Include fixed fields and a typical user callchain.
        let record = (u64::from(stack) + 128 + 128 * 8).min(u16::MAX as u64);
        let samples = freq.saturating_mul(30).div_ceil(1000).max(12);
        let target = record.saturating_mul(samples).min(MAX_DATA as u64) as usize;
        let target = target.next_power_of_two().max(BASE_PAGES * page);
        let budget = (MAX_GROUP as u64).min(memory).min(locked);
        let mut pages = target / page;
        while pages > BASE_PAGES && ((pages + 1) * page) as u64 > budget / rings as u64 {
            pages /= 2;
        }
        let reason = (pages * page < target).then_some(if budget == locked {
            "locked memory"
        } else if budget == memory {
            "memory"
        } else {
            "group cap"
        });
        Ok(Self {
            pages,
            target,
            budget,
            reason,
        })
    }

    pub(in crate::host::linux) fn reduce(&mut self, err: &io::Error) -> bool {
        if self.pages == BASE_PAGES || !err.get_ref().is_some_and(|e| e.is::<MappingPressure>()) {
            return false;
        }
        self.pages /= 2;
        self.reason = Some("mmap refused");
        true
    }
}

#[derive(Debug)]
struct MappingPressure(io::Error, usize);

impl std::fmt::Display for MappingPressure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "perf mmap of {} bytes failed ({}). Check RLIMIT_MEMLOCK, perf_event_mlock_kb and free memory or select fewer --pmu events",
            self.1, self.0
        )
    }
}

impl std::error::Error for MappingPressure {}

pub(super) fn map_error(err: io::Error, len: usize) -> io::Error {
    if matches!(
        err.raw_os_error(),
        Some(libc::EPERM | libc::EACCES | libc::ENOMEM | libc::EAGAIN | libc::ENOSPC)
    ) {
        io::Error::other(MappingPressure(err, len))
    } else {
        err
    }
}

#[derive(Default)]
pub(super) struct Rings {
    pub(super) live: Vec<(Ring, i32)>,
    pub(super) peak_rings: usize,
    pub(super) pressure: Pressure,
}

impl Rings {
    pub(super) fn read(&mut self, records: &mut Vec<Record>) -> Result<()> {
        for (ring, cpu) in &mut self.live {
            ring.read(*cpu, &mut self.pressure, records)?;
        }
        Ok(())
    }

    pub(super) fn store(
        &self,
        db: &rusqlite::Connection,
        plan: Option<Plan>,
        stack: u32,
        lost: u64,
    ) -> Result<()> {
        let Some((ring, _)) = self.live.first() else {
            return Ok(());
        };
        let losses: Vec<_> = self
            .pressure
            .losses
            .iter()
            .map(
                |(&(cpu, event), &count)| json!({"cpu":cpu, "event":event, "lost":unsigned(count)}),
            )
            .collect();
        if self
            .pressure
            .losses
            .values()
            .try_fold(0u64, |sum, n| sum.checked_add(*n))
            != Some(lost)
        {
            return Err("inconsistent perf loss totals".into());
        }
        let report = json!({
            "stack_bytes":plan.map(|_|stack),
            "data_bytes_per_ring":ring.data_size,
            "target_data_bytes":plan.map(|p|p.target),
            "growth_budget_bytes":plan.map(|p|p.budget),
            "limited_by":plan.and_then(|p|p.reason),
            "peak_rings":self.peak_rings,
            "peak_mapped_bytes":self.peak_rings.checked_mul(ring.map_len).ok_or("perf mapping size overflow")?,
            "peak_pending_bytes":self.pressure.peak,
            "peak_cpu": self.pressure.peak_cpu,
            "peak_event": self.pressure.peak_event,
            "peak_fill_fraction":self.pressure.peak as f64 / ring.data_size as f64,
            "losses":losses
        });
        db.execute(
            "INSERT INTO run_meta VALUES ('perf_buffers', ?1)",
            [report.to_string()],
        )?;
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct Pressure {
    pub(super) peak: usize,
    pub(super) peak_cpu: Option<u32>,
    pub(super) peak_event: Option<&'static str>,
    losses: BTreeMap<(Option<u32>, &'static str), u64>,
}

impl Pressure {
    pub(super) fn record(&mut self, cpu: i32, event: Event, record: &Record) -> Result<()> {
        if let Kind::Lost(n) = record.kind {
            // The trailer names the CPU reporting accumulated loss. Only a
            // CPU-bound ring also identifies where the records were lost.
            let count = self
                .losses
                .entry((u32::try_from(cpu).ok(), event.name))
                .or_default();
            *count = count.checked_add(n).ok_or("perf ring loss exceeds u64")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizing_includes_each_metadata_page_and_bounds_bursts() {
        let plan = |rings, hz, stack, locked| {
            Plan::size(4096, rings, hz, stack, u64::MAX, locked).unwrap()
        };
        assert_eq!(plan(32, 997, 32768, u64::MAX).pages, 256);
        assert_eq!(plan(32, 997, 8192, u64::MAX).pages, 128);
        assert_eq!(plan(1, 997, 65408, u64::MAX).pages, 512);
        assert_eq!(plan(1, 99, 32768, u64::MAX).pages, 128);
        assert_eq!(plan(1, 1999, 32768, u64::MAX).pages, 512);
        assert_eq!(plan(32 * 2, 997, 32768, u64::MAX).pages, 128);
        assert_eq!(plan(1, u64::MAX, 65408, u64::MAX).pages, 1024);
        assert_eq!(plan(usize::MAX, 997, 32768, u64::MAX).pages, BASE_PAGES);
        assert_eq!(plan(32, 997, 32768, 32 * 257 * 4096).pages, 256);
        assert_eq!(plan(32, 997, 32768, 32 * 257 * 4096 - 1).pages, 128);
        assert_eq!(plan(32, 997, 32768, 0).reason, Some("locked memory"));
        assert_eq!(
            Plan::size(4096, 32, 997, 32768, 8 << 20, u64::MAX)
                .unwrap()
                .pages,
            BASE_PAGES
        );
        assert_eq!(
            Plan::size(65536, 1, 997, 32768, u64::MAX, u64::MAX)
                .unwrap()
                .pages,
            BASE_PAGES
        );
        assert!(Plan::sampling(usize::MAX, 2, 997, 32768, true).is_err());
    }

    #[test]
    fn mmap_refusal_preserves_base_capacity_and_does_not_mask_event_denial() {
        let mut plan = Plan::size(4096, 1, 997, 32768, u64::MAX, u64::MAX).unwrap();
        assert!(!plan.reduce(&io::Error::from_raw_os_error(libc::EPERM)));
        assert!(!plan.reduce(&map_error(io::Error::from_raw_os_error(libc::EINVAL), 4096)));
        let refused = map_error(io::Error::from_raw_os_error(libc::EPERM), 1052672);
        assert!(plan.reduce(&refused));
        assert_eq!(plan.pages, 128);
        assert!(plan.reduce(&refused));
        assert_eq!(plan.pages, BASE_PAGES);
        assert!(!plan.reduce(&refused));
        assert_eq!(plan.reason, Some("mmap refused"));
        let message = super::super::open_error(refused, super::super::CPU_CLOCK);
        assert!(message.contains("RLIMIT_MEMLOCK") && !message.contains("CAP_PERFMON"));
    }
}
