//! Reclaim dead pages below parked tasks without cooling frequently run tasks.
use super::{Scheduler, State, Task, clock};
use std::ptr;

/// Waiting stacks in the previous batch. Dispatch moves a task back to
/// `Scheduler::warm` before it can have any pages reclaimed.
#[derive(Default)]
pub(super) struct StackCooling {
    pending: *mut Task,
    current: bool,
    due: u64,
}

impl Scheduler {
    /// Give a dispatched task a fresh cooling delay.
    ///
    /// # Safety
    /// The serial dispatcher has exclusive custody of `task`, which is live.
    #[inline]
    pub(super) unsafe fn mark_warm(&mut self, task: *mut Task) {
        // SAFETY: per the contract; the warm list holds only live tasks.
        unsafe {
            let current = self.tasks.cooling.current;
            if (*task).warm == current && !(*task).warm_previous.is_null() {
                return;
            }
            self.unmark_warm(task);
            (*task).warm = current;
            (*task).warm_previous = task;
            (*task).warm_next = self.warm;
            if !self.warm.is_null() {
                (*self.warm).warm_previous = task;
            }
            self.warm = task;
        }
    }

    /// # Safety
    /// `task` is live and owned by this scheduler's dispatcher.
    pub(super) unsafe fn unmark_warm(&mut self, task: *mut Task) {
        // SAFETY: per the contract; warm neighbours are live tasks.
        unsafe {
            let (previous, next) = ((*task).warm_previous, (*task).warm_next);
            if previous.is_null() {
                return;
            }
            if previous == task {
                if (*task).warm == self.tasks.cooling.current {
                    self.warm = next;
                } else {
                    self.tasks.cooling.pending = next;
                }
            } else {
                (*previous).warm_next = next;
            }
            if !next.is_null() {
                (*next).warm_previous = if previous == task { next } else { previous };
            }
            (*task).warm_previous = ptr::null_mut();
            (*task).warm = false;
        }
    }

    /// Reclaim off-CPU stacks after a cooling delay that survives short
    /// wakes. Process a bounded batch before going back to readiness.
    #[cfg_attr(hirsel_runtime_size, optimize(size))]
    pub(super) fn stack_cooling_deadline(&mut self, deadline: Option<u64>) -> Option<u64> {
        #[cfg(feature = "sim-world")]
        if crate::sim_hooks::is_active() {
            return deadline;
        }
        if self.warm_stacks_empty() {
            return deadline;
        }
        let now = clock::turn_monotonic_ns();
        if !self.tasks.cooling.pending.is_null() && now >= self.tasks.cooling.due {
            self.cool_parked_stacks();
            if !self.tasks.cooling.pending.is_null() {
                return Some(deadline.map_or(now, |at| at.min(now)));
            }
        }
        let cooling = &mut self.tasks.cooling;
        if cooling.pending.is_null() {
            if self.warm.is_null() {
                return deadline;
            }
            cooling.pending = std::mem::replace(&mut self.warm, ptr::null_mut());
            cooling.current = !cooling.current;
            cooling.due = now.saturating_add(crate::task_heap::RELEASE_DELAY_MS as u64 * 1_000_000);
        }
        Some(deadline.map_or(cooling.due, |at| at.min(cooling.due)))
    }

    pub(super) fn warm_stacks_empty(&self) -> bool {
        self.warm.is_null() && self.tasks.cooling.pending.is_null()
    }

    fn cool_parked_stacks(&mut self) {
        const BATCH: usize = 64;
        // SAFETY: the serial dispatcher has exclusive custody of these tasks.
        // A waiting stack's saved SP begins the switch frame, below the
        // caller's live frames and any caller red zone.
        unsafe {
            for _ in 0..BATCH {
                let task = self.tasks.cooling.pending;
                if task.is_null() {
                    break;
                }
                self.unmark_warm(task);
                if ((*task).state.local_wait() || (*task).state == State::Provider)
                    && let Some(stack) = &(*task).stack
                {
                    stack.discard_below((*task).sp.addr());
                }
            }
        }
    }
}
