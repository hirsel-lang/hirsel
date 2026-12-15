//! Process-wide evidence for the slot laws. Hold one lock across each mmap
//! and munmap so even a concurrent release and reserve have an exact peak.
//! Opening pages, replacing them in place and caching a slot change no bytes.
use super::*;
use crate::proof::{Fixture, growth_module, root};
use hirsel_core_ids::foreign_settings::FIBER_BYTES;
use hirsel_test_platform::process::run_isolated;
use std::sync::{LazyLock, MutexGuard};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Totals {
    mapped: usize,
    peak: usize,
    reservations: usize,
    releases: usize,
    pub(super) reuses: usize,
    pub(super) failures: usize,
}

pub(super) fn lock() -> MutexGuard<'static, Totals> {
    static TOTALS: LazyLock<Mutex<Totals>> = LazyLock::new(Mutex::default);
    TOTALS.lock().unwrap()
}

impl Totals {
    pub(super) fn reserve(&mut self, len: usize) {
        self.mapped += round_up(len, page());
        self.peak = self.peak.max(self.mapped);
        self.reservations += 1;
    }

    pub(super) fn release(&mut self, len: usize) {
        self.mapped -= round_up(len, page());
        self.releases += 1;
    }
}

fn snapshot() -> Totals {
    *lock()
}

const MEMORY: usize = (1 << 32) + 2 * (32 << 20);

#[test]
fn simultaneous_runs_keep_mappings_after_guest_refund() {
    if run_isolated("slots::reservations::simultaneous_runs_keep_mappings_after_guest_refund") {
        return;
    }
    let one = MEMORY + FIBER_BYTES as usize + page();
    let first = growth_module();
    let second = growth_module();
    // Each engine owns a distinct run cache. Keep one task and its store
    // alive while the other task instantiates, grows and refunds its pages.
    std::thread::scope(|scope| {
        let (ready, wait) = std::sync::mpsc::channel();
        let (finish, hold) = std::sync::mpsc::channel();
        let guest = &first;
        scope.spawn(move || {
            // SAFETY: this root owns the fixture and its payer throughout.
            root(|ctx| unsafe {
                let mut fixture = Fixture::new(ctx, guest, "grow");
                assert_eq!(
                    fixture
                        .call(ctx, 1, &mut |_, _, _, _| unreachable!())
                        .unwrap(),
                    1
                );
                ready.send(()).unwrap();
                hold.recv().unwrap();
            });
        });
        wait.recv().unwrap();
        assert_eq!(snapshot().mapped, one);
        // SAFETY: this independent root owns the second store and payer.
        root(|ctx| unsafe {
            let before = (*ctx).available();
            let mut fixture = Fixture::new(ctx, &second, "grow");
            assert_eq!(before - (*ctx).available(), 65536);
            for (pages, expected) in [(1, 1), (4096, -1), (2048, -1)] {
                assert_eq!(
                    fixture
                        .call(ctx, pages, &mut |_, _, _, _| unreachable!())
                        .unwrap(),
                    expected
                );
                assert_eq!(before - (*ctx).available(), 2 * 65536);
                assert_eq!(snapshot().mapped, 2 * one);
            }
            drop(fixture);
            assert_eq!((*ctx).available(), before);
            assert_eq!(snapshot().mapped, 2 * one);
        });
        finish.send(()).unwrap();
    });
    let idle = snapshot();
    assert_eq!((idle.mapped, idle.peak), (2 * one, 2 * one));
    assert_eq!((idle.reservations, idle.releases, idle.failures), (4, 0, 0));
    drop(first);
    assert_eq!(
        snapshot(),
        Totals {
            mapped: one,
            releases: 2,
            ..idle
        }
    );
    drop(second);
    assert_eq!(
        snapshot(),
        Totals {
            mapped: 0,
            releases: 4,
            ..idle
        }
    );
}

#[test]
fn cache_hits_and_overflow_release_each_mapping_once() {
    if run_isolated("slots::reservations::cache_hits_and_overflow_release_each_mapping_once") {
        return;
    }
    let creator = Creator(Arc::new(Slots::new(FIBER_BYTES)));
    let pair = || {
        let memory = creator
            .new_memory(
                MemoryType::new(1, None),
                65536,
                None,
                Some(1 << 32),
                32 << 20,
            )
            .unwrap();
        let stack = creator.new_stack(page() + 1, true).unwrap();
        (memory, stack)
    };
    let bytes = MEMORY + 3 * page();
    let cached = Totals {
        mapped: bytes,
        peak: bytes,
        reservations: 2,
        ..Totals::default()
    };
    let first = pair();
    let addresses = (first.0.as_ptr(), first.1.top());
    drop(first);
    assert_eq!(snapshot(), cached);
    let used = pair();
    assert_eq!((used.0.as_ptr(), used.1.top()), addresses);
    assert_eq!(
        snapshot(),
        Totals {
            reuses: 2,
            ..cached
        }
    );
    let extra = pair();
    drop(used);
    assert_eq!(snapshot().mapped, 2 * bytes);
    drop(extra);
    let full = Totals {
        peak: 2 * bytes,
        reservations: 4,
        releases: 2,
        reuses: 2,
        ..cached
    };
    assert_eq!(snapshot(), full);
    drop(creator);
    assert_eq!(
        snapshot(),
        Totals {
            mapped: 0,
            releases: 4,
            ..full
        }
    );
}

#[cfg(target_os = "linux")]
#[test]
fn failed_reservation_stops_only_the_requesting_run() {
    use hirsel_rt_kernel::run_stop::{Execution, ExecutionScope, Stop};

    if run_isolated("slots::reservations::failed_reservation_stops_only_the_requesting_run") {
        return;
    }
    let other = Creator(Arc::new(Slots::new(0)));
    let stack = other.new_stack(1, false).unwrap();
    let run = Execution::contained();
    // SAFETY: the execution outlives this thread's only binding.
    let _scope = unsafe { ExecutionScope::enter(&run) };
    let creator = Creator(Arc::new(Slots::new(0)));
    // An unaligned guard makes mprotect fail after mmap succeeded.
    // The short-lived mapping contributes its rounded size to the peak.
    let result = creator.new_memory(MemoryType::new(1, None), 65536, None, Some(65536), 1);
    assert!(result.is_err());
    assert_eq!(run.stop(), None);
    let before = snapshot();
    assert_eq!(before.mapped, 2 * page());
    assert_eq!(before.peak, before.mapped + 65536 + page());
    assert_eq!(
        (before.reservations, before.releases, before.failures),
        (2, 1, 0)
    );
    // A single contiguous range wider than Linux user address space.
    let result = creator.new_memory(MemoryType::new(1, None), 65536, None, Some(1 << 60), 0);
    assert!(result.is_err());
    assert_eq!(run.stop(), Some(Stop::from_static(b"HostMemory")));
    assert_eq!(
        snapshot(),
        Totals {
            failures: 1,
            ..before
        }
    );
    drop(stack);
    assert_eq!(
        snapshot(),
        Totals {
            mapped: 0,
            releases: 2,
            failures: 1,
            ..before
        }
    );
}
