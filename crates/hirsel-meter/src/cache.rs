use serde::Serialize;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::Instant;

#[derive(Clone, Copy)]
pub enum CacheCount {
    RequestLocalHit,
    BodyLocalHit,
    NativeObjectLocalHit,
    PackageImageLocalHit,
    TestVerdictLocalHit,
    StoreLocalHit,
    NativeObjectRemoteHit,
    PackageImageRemoteHit,
    TestVerdictRemoteHit,
    RequestMiss,
    BodyMiss,
    NativeObjectMiss,
    TestVerdictMiss,
    StoreLocalMiss,
    RemoteMiss,
    MissRequestAbsent,
    MissRequestLimits,
    MissRequestExecutable,
    MissRequestWithdrawn,
    MissRequestAuthority,
    MissTestCold,
    MissTestRerun,
    MissTestDamaged,
    MissTestMissingEvidence,
    MissTestDisputed,
    LocalBytesRead,
    LocalBytesWritten,
    RemoteBytesFetched,
    CheckingNs,
    CodegenNs,
    LinkNs,
    ExecuteNs,
}

pub(crate) const COUNTS: usize = CacheCount::ExecuteNs as usize + 1;

static ACTIVE: AtomicUsize = AtomicUsize::new(0);
static COUNTED: [AtomicU64; COUNTS] = [const { AtomicU64::new(0) }; COUNTS];

#[inline]
pub fn active() -> bool {
    ACTIVE.load(Ordering::Relaxed) > 0
}

pub(crate) fn enter() {
    ACTIVE.fetch_add(1, Ordering::AcqRel);
}

pub(crate) fn leave() {
    ACTIVE.fetch_sub(1, Ordering::AcqRel);
}

#[inline]
pub fn record(kind: CacheCount, n: u64) {
    if n != 0 && active() {
        COUNTED[kind as usize].fetch_add(n, Ordering::Relaxed);
    }
}

pub(crate) fn snapshot() -> [u64; COUNTS] {
    std::array::from_fn(|i| COUNTED[i].load(Ordering::Relaxed))
}

pub struct Timer {
    kind: CacheCount,
    start: Instant,
}

#[inline]
pub fn timer(kind: CacheCount) -> Option<Timer> {
    active().then(|| Timer {
        kind,
        start: Instant::now(),
    })
}

impl Drop for Timer {
    fn drop(&mut self) {
        let elapsed = self.start.elapsed().as_nanos().min(u64::MAX as u128) as u64;
        COUNTED[self.kind as usize].fetch_add(elapsed, Ordering::Relaxed);
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct LocalHits {
    pub request_records: u64,
    pub bodies: u64,
    pub native_objects: u64,
    pub package_images: u64,
    pub test_verdicts: u64,
    pub store_reads: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct RemoteHits {
    pub native_objects: u64,
    pub package_images: u64,
    pub test_verdicts: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Misses {
    pub request_records: u64,
    pub bodies: u64,
    pub native_objects: u64,
    pub test_verdicts: u64,
    pub store_reads: u64,
    pub remote_reads: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct MissReasons {
    pub request_absent: u64,
    pub request_limits: u64,
    pub request_executable: u64,
    pub request_withdrawn: u64,
    pub request_authority: u64,
    pub test_cold: u64,
    pub test_rerun: u64,
    pub test_damaged: u64,
    pub test_missing_evidence: u64,
    pub test_disputed: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Bytes {
    pub local_read: u64,
    pub local_written: u64,
    pub remote_fetched: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct TimingsNs {
    pub checking: u64,
    pub codegen: u64,
    pub link: u64,
    pub execute: u64,
    pub rebuild: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct CacheStats {
    pub local_hits: LocalHits,
    pub remote_hits: RemoteHits,
    pub misses: Misses,
    pub miss_reasons: MissReasons,
    pub bytes: Bytes,
    pub timings_ns: TimingsNs,
}

impl CacheStats {
    pub(crate) fn since(start: &[u64; COUNTS]) -> Self {
        let now = snapshot();
        let n = |kind: CacheCount| now[kind as usize].saturating_sub(start[kind as usize]);
        let checking = n(CacheCount::CheckingNs);
        let codegen = n(CacheCount::CodegenNs);
        let link = n(CacheCount::LinkNs);
        let execute = n(CacheCount::ExecuteNs);
        Self {
            local_hits: LocalHits {
                request_records: n(CacheCount::RequestLocalHit),
                bodies: n(CacheCount::BodyLocalHit),
                native_objects: n(CacheCount::NativeObjectLocalHit),
                package_images: n(CacheCount::PackageImageLocalHit),
                test_verdicts: n(CacheCount::TestVerdictLocalHit),
                store_reads: n(CacheCount::StoreLocalHit),
            },
            remote_hits: RemoteHits {
                native_objects: n(CacheCount::NativeObjectRemoteHit),
                package_images: n(CacheCount::PackageImageRemoteHit),
                test_verdicts: n(CacheCount::TestVerdictRemoteHit),
            },
            misses: Misses {
                request_records: n(CacheCount::RequestMiss),
                bodies: n(CacheCount::BodyMiss),
                native_objects: n(CacheCount::NativeObjectMiss),
                test_verdicts: n(CacheCount::TestVerdictMiss),
                store_reads: n(CacheCount::StoreLocalMiss),
                remote_reads: n(CacheCount::RemoteMiss),
            },
            miss_reasons: MissReasons {
                request_absent: n(CacheCount::MissRequestAbsent),
                request_limits: n(CacheCount::MissRequestLimits),
                request_executable: n(CacheCount::MissRequestExecutable),
                request_withdrawn: n(CacheCount::MissRequestWithdrawn),
                request_authority: n(CacheCount::MissRequestAuthority),
                test_cold: n(CacheCount::MissTestCold),
                test_rerun: n(CacheCount::MissTestRerun),
                test_damaged: n(CacheCount::MissTestDamaged),
                test_missing_evidence: n(CacheCount::MissTestMissingEvidence),
                test_disputed: n(CacheCount::MissTestDisputed),
            },
            bytes: Bytes {
                local_read: n(CacheCount::LocalBytesRead),
                local_written: n(CacheCount::LocalBytesWritten),
                remote_fetched: n(CacheCount::RemoteBytesFetched),
            },
            timings_ns: TimingsNs {
                checking,
                codegen,
                link,
                execute,
                rebuild: checking.saturating_add(codegen).saturating_add(link),
            },
        }
    }
}
