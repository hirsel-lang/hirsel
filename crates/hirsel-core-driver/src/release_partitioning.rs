//! How a release unit is cut into partitions and how many of them lower at
//! once, with the settings a test puts in their place.

#[cfg(any(test, feature = "native-test-fixtures"))]
std::thread_local! {
    pub static RELEASE_LOWERED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// The partition bound in place of [`partition_instructions`]: a test
    /// lowers a small unit in partitions.
    ///
    /// [`partition_instructions`]: hirsel_llvm_lazy::core::partition_instructions
    pub static RELEASE_PARTITION: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    /// The jobs in place of [`hirsel_guard::jobs`], and the memory left in
    /// place of the limit's: a test builds a unit on one worker, on several,
    /// and on as many as a small budget holds.
    pub static RELEASE_JOBS: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    pub static RELEASE_BUDGET: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
    /// The most partitions any build lowered and optimised at once.
    pub static RELEASE_PEAK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The memory one partition takes at its peak, in the O3 pipeline: about
/// 450 MiB for a partition at the bound
/// ([`hirsel_llvm_lazy::core::partition_instructions`]). Code generation's
/// own workers hold far less (64 MiB each in `parts.cpp`).
pub const PARTITION_PEAK: u64 = 450 << 20;

/// The memory one compute partition takes at its peak, from construction
/// through `default<O2>` and object emission, at the bound
/// ([`hirsel_llvm_lazy::core::compute::COMPUTE_PARTITION_INSTRUCTIONS`]) (V2 P3).
pub(crate) const COMPUTE_PARTITION_PEAK: u64 = 192 << 20;

/// How many partitions lower and optimise at once: the build's jobs, and no
/// more than the memory the limit leaves holds at [`PARTITION_PEAK`] each,
/// so a wide machine stays within the limit. Always at least one, which is
/// the serial build.
pub(super) fn partition_workers() -> usize {
    workers(PARTITION_PEAK)
}

/// [`partition_workers`] for a compute module's partitions, at
/// [`COMPUTE_PARTITION_PEAK`] each.
pub(crate) fn compute_partition_workers() -> usize {
    workers(COMPUTE_PARTITION_PEAK)
}

/// What the release std prebuild keeps beside its module workers: the
/// calling thread's run of generated objects before it puts and commits
/// them, LLVM code generation threads, and allocator slack. Without it, 8
/// workers at [`PARTITION_PEAK`] took the whole 3.7 GiB a 4 GiB limit left
/// the platform pack, and LLVM failed to allocate.
pub(crate) const STD_MODULE_RESERVE: u64 = 1 << 30;

/// How many release std modules lower, optimise and generate at once. A
/// module is cut at the partition bound, so it peaks at [`PARTITION_PEAK`]
/// like a partition, in the memory left beyond [`STD_MODULE_RESERVE`].
pub(crate) fn std_module_workers() -> usize {
    let (jobs, left) = budget();
    std_module_width(jobs, left)
}

/// [`std_module_workers`] for `jobs` and `left` bytes under the limit.
fn std_module_width(jobs: usize, left: Option<u64>) -> usize {
    width(
        jobs,
        left.map(|left| left.saturating_sub(STD_MODULE_RESERVE)),
        PARTITION_PEAK,
    )
}

fn workers(peak: u64) -> usize {
    let (jobs, left) = budget();
    width(jobs, left, peak)
}

/// The build's jobs, and the memory the limit leaves (none without a limit),
/// or a test's.
fn budget() -> (usize, Option<u64>) {
    let jobs = hirsel_guard::jobs();
    let left = hirsel_guard::limit()
        .map(|limit| limit.saturating_sub(hirsel_guard::data_used().unwrap_or(0)));
    #[cfg(any(test, feature = "native-test-fixtures"))]
    let (jobs, left) = (
        RELEASE_JOBS.get().unwrap_or(jobs),
        RELEASE_BUDGET.get().or(left),
    );
    (jobs, left)
}

fn width(jobs: usize, left: Option<u64>, peak: u64) -> usize {
    let held = left.map_or(usize::MAX, |left| {
        usize::try_from(left / peak).unwrap_or(usize::MAX)
    });
    jobs.min(held).max(1)
}

/// The size above which the direct release unit lowers in partitions
/// ([`hirsel_llvm_lazy::core::partition_instructions`]), or a test's.
pub(super) fn partition_bound() -> usize {
    #[cfg(any(test, feature = "native-test-fixtures"))]
    if let Some(bound) = RELEASE_PARTITION.get() {
        return bound;
    }
    hirsel_llvm_lazy::core::partition_instructions()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The platform pack under the default 4 GiB limit on 32 CPUs, with the
    /// 370 MiB it held when the prebuild started: 8 workers at
    /// [`PARTITION_PEAK`] took all 3.7 GiB left and LLVM failed to allocate.
    /// (4096 - 370 - 1024) MiB / 450 MiB is 6 workers. At every width above
    /// one, the workers' peaks and the reserve fit in what is left.
    #[test]
    fn std_module_workers_keep_the_reserve() {
        const MIB: u64 = 1 << 20;
        assert_eq!(std_module_width(32, Some((4096 - 370) * MIB)), 6);
        assert_eq!(std_module_width(32, None), 32);
        assert_eq!(std_module_width(32, Some(STD_MODULE_RESERVE)), 1);
        for left in (0..16 << 10).step_by(37).map(|mib| mib * MIB) {
            let width = std_module_width(32, Some(left));
            assert!(
                width == 1 || width as u64 * PARTITION_PEAK + STD_MODULE_RESERVE <= left,
                "{width} workers in {left} bytes"
            );
        }
    }
}
