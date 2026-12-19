//! Numeric settings bound by explicit native profiling observers.
use crate::setting::Field;

/// CPU sampling frequency in Hz for an explicit run or attach. Linux checks the kernel sampling ceiling. macOS accepts up to 1000000 Hz.
pub const CPU_HZ: Field = Field {
    key: "host.prof.cpu_hz",
    default: 997,
    min: 1,
    max: u64::MAX,
};

/// Linux CPU stack snapshots take 8 through 65408 bytes in multiples of eight. Other providers refuse this setting.
pub const STACK_BYTES: Field = Field {
    key: "host.prof.stack_bytes",
    default: 32768,
    min: 8,
    max: 65408,
};

/// Linux live sampled memory waits this many milliseconds between residency observations. The positive interval must convert to nanoseconds.
pub const RSS_MS: Field = Field {
    key: "host.prof.rss_ms",
    default: 10,
    min: 1,
    max: u64::MAX / 1_000_000,
};

/// Replay memory retains this many highest-utilization scopes. Zero keeps none. An explicit count may not exceed the observation entry budget.
pub const NEAR_MISSES: Field = Field {
    key: "host.prof.near_misses",
    default: 20,
    min: 0,
    max: 1048576,
};

/// Replay memory includes scopes at or above this percentage of their byte limit, from 0 through 100.
pub const THRESHOLD: Field = Field {
    key: "host.prof.threshold",
    default: 80,
    min: 0,
    max: 100,
};

/// Explicit memory observation can track 1 through 1048576 entries. Exhaustion records lost state in the capture.
pub const MEM_ENTRIES: Field = Field {
    key: "host.prof.mem_entries",
    default: 65536,
    min: 1,
    max: 1048576,
};

/// Sampled memory takes one byte in this many on average, so an allocation of n bytes is included with probability 1 - (1 - 1/rate)^n. One samples every allocation; the ceiling is 1 TiB.
pub const MEM_RATE: Field = Field {
    key: "host.prof.mem_rate",
    default: 524288,
    min: 1,
    max: 1 << 40,
};

/// A rolling capture holds producer buffers, retained history, bookkeeping and snapshot working space within this many bytes. Setting it selects rolling capture.
pub const RECORDER_BYTES: Field = Field {
    key: "host.prof.recorder_bytes",
    default: 0,
    min: 1048576,
    max: isize::MAX as u64,
};

/// A rolling capture saves one snapshot for each request observed open this many nanoseconds.
pub const SNAPSHOT_AFTER_NS: Field = Field {
    key: "host.prof.snapshot_after_ns",
    default: 0,
    min: 1,
    max: u64::MAX,
};

/// Transport of memory settings from an explicit observer to its own child.
pub const MEMORY_ENV: [&str; 5] = [
    "HIRSEL_OBSERVER_RSS_MS",
    "HIRSEL_OBSERVER_NEAR_MISSES",
    "HIRSEL_OBSERVER_THRESHOLD",
    "HIRSEL_OBSERVER_MEM_ENTRIES",
    "HIRSEL_OBSERVER_MEM_RATE",
];

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub struct Memory {
    pub rss_ms: u64,
    pub near_misses: u64,
    pub threshold: u64,
    pub mem_entries: u64,
    pub mem_rate: u64,
}

impl Default for Memory {
    fn default() -> Self {
        Self {
            rss_ms: RSS_MS.default,
            near_misses: NEAR_MISSES.default,
            threshold: THRESHOLD.default,
            mem_entries: MEM_ENTRIES.default,
            mem_rate: MEM_RATE.default,
        }
    }
}

impl Memory {
    pub fn check(self) -> Result<Self, String> {
        RSS_MS.check(self.rss_ms)?;
        NEAR_MISSES.check(self.near_misses)?;
        THRESHOLD.check(self.threshold)?;
        MEM_ENTRIES.check(self.mem_entries)?;
        MEM_RATE.check(self.mem_rate)?;
        if self.near_misses > self.mem_entries {
            return Err("host.prof.near_misses exceeds host.prof.mem_entries".into());
        }
        Ok(self)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum MemMode {
    Exact,
    Sampled,
}

impl MemMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Exact => "exact",
            Self::Sampled => "sampled",
        }
    }
}
