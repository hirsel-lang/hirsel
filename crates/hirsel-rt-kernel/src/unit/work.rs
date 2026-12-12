//! Work queues for untied units. The worker owns its private slot. Other workers
//! steal from the back of its local queue when they run dry, and take from its
//! front on their fairness turn. A unit woken into the private slot waits there
//! for its sender's next switch only until the slot's grace passes; a sender
//! still running then shares it with a free worker (`share_private_from`).
use super::Mutex;
use super::atomics::{AtomicPtr, AtomicU32, AtomicU64, AtomicUsize};
use std::{cell::Cell, collections::VecDeque, ptr, sync::atomic::Ordering};

/// A pinned unit directory entry. The directory owns lifetime and reuse.
pub struct UnitPointer<T>(pub *const T);
impl<T> Clone for UnitPointer<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for UnitPointer<T> {}
// SAFETY: the handle never dereferences the pointer. The scheduler that takes
// it resumes the unit under the directory's exclusive dispatch protocol.
unsafe impl<T: Sync> Send for UnitPointer<T> {}

#[derive(Clone, Copy)]
pub enum Queue {
    Private,
    Local,
    Injector,
    Stolen,
}

use crate::returns::CachePadded;

pub struct WorkQueues<T> {
    locals: Vec<Mutex<VecDeque<UnitPointer<T>>>>,
    /// Approximate count of units queued on each worker's local queue, used as
    /// a lock-free hint when selecting which parked worker to wake.
    local_queued: Vec<AtomicUsize>,
    lifo: Vec<AtomicPtr<T>>,
    /// When the private slot's unit arrived there.
    lifo_at: Vec<AtomicU64>,
    lifo_runs: Vec<AtomicU32>,
    injector: Mutex<VecDeque<UnitPointer<T>>>,
    /// Isolated on its own cache line so `idle_search`'s spin-loop loads never
    /// false-share with `injector` lock traffic.
    queued: CachePadded<AtomicUsize>,
}

const LIFO_RUNS: u32 = 3;
const FAIR_EVERY: i32 = 61;
thread_local! {
    // At 0, give the injector priority. At -1, give sibling queues priority.
    static TURNS_LEFT: Cell<i32> = const { Cell::new(FAIR_EVERY - 1) };
    static NEXT_SIBLING: Cell<usize> = const { Cell::new(0) };
}

impl<T> WorkQueues<T> {
    pub fn new(workers: usize) -> Self {
        Self {
            locals: (0..workers).map(|_| Mutex::new(VecDeque::new())).collect(),
            local_queued: (0..workers).map(|_| AtomicUsize::new(0)).collect(),
            lifo: (0..workers)
                .map(|_| AtomicPtr::new(ptr::null_mut()))
                .collect(),
            lifo_at: (0..workers).map(|_| AtomicU64::new(0)).collect(),
            lifo_runs: (0..workers).map(|_| AtomicU32::new(0)).collect(),
            injector: Mutex::new(VecDeque::new()),
            queued: CachePadded(AtomicUsize::new(0)),
        }
    }

    pub fn queued(&self, order: Ordering) -> usize {
        self.queued.load(order)
    }
    pub fn local_queued(&self, ix: usize, order: Ordering) -> usize {
        self.local_queued[ix].load(order)
    }
    pub fn private(&self, ix: usize) -> Option<&AtomicPtr<T>> {
        self.lifo.get(ix)
    }

    /// Queue `unit` from worker `ix`. A unit sending on its turn (`turn` is
    /// the time it sends) fills the private slot and wakes no one; a displaced
    /// or non-turn unit routes to its `target` worker queue when known.
    pub fn enqueue(
        &self,
        ix: usize,
        turn: Option<u64>,
        unit: UnitPointer<T>,
        target: impl Fn(UnitPointer<T>) -> Option<usize>,
        notify: impl FnOnce(Option<usize>),
    ) {
        if ix < self.locals.len()
            && let Some(at) = turn
        {
            let prev = self.lifo[ix].load(Ordering::Relaxed);
            self.lifo[ix].store(unit.0.cast_mut(), Ordering::Relaxed);
            self.lifo_at[ix].store(at, Ordering::Relaxed);
            if !prev.is_null() {
                let displaced = UnitPointer(prev);
                let preferred = target(displaced);
                self.push(preferred.or(Some(ix)), displaced);
                notify(preferred);
            }
            return;
        }
        let preferred = target(unit);
        self.push(
            preferred.or_else(|| (ix < self.locals.len()).then_some(ix)),
            unit,
        );
        notify(preferred);
    }
    /// The owning worker cannot finish its turn. Let a searcher claim the
    /// task it would otherwise run from its private slot, returning the
    /// shared unit's preferred worker when a unit was shared.
    pub fn share_private(
        &self,
        ix: usize,
        target: impl FnOnce(UnitPointer<T>) -> Option<usize>,
    ) -> Option<Option<usize>> {
        let private = self.lifo[ix].swap(ptr::null_mut(), Ordering::Relaxed);
        if !private.is_null() {
            let unit = UnitPointer(private);
            let preferred = target(unit);
            self.push(preferred.or(Some(ix)), unit);
            Some(preferred)
        } else {
            None
        }
    }
    /// Share the private slot's unit if it arrived at or before `cutoff`, and
    /// return its preferred worker if it did. Its sender kept its turn past
    /// the slot's grace, so a searcher takes the unit rather than wait for
    /// the sender's slice.
    pub fn share_private_from(
        &self,
        ix: usize,
        cutoff: u64,
        target: impl FnOnce(UnitPointer<T>) -> Option<usize>,
    ) -> Option<Option<usize>> {
        if self.lifo[ix].load(Ordering::Relaxed).is_null()
            || self.lifo_at[ix].load(Ordering::Relaxed) > cutoff
        {
            return None;
        }
        self.share_private(ix, target)
    }
    pub fn push(&self, local: Option<usize>, unit: UnitPointer<T>) {
        let queue = local.map_or(&self.injector, |ix| &self.locals[ix]);
        queue
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push_back(unit);
        if let Some(ix) = local {
            self.local_queued[ix].fetch_add(1, Ordering::Relaxed);
        }
        self.queued.fetch_add(1, Ordering::SeqCst);
    }
    #[inline]
    fn pop_injector(&self) -> Option<UnitPointer<T>> {
        self.injector
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .pop_front()
    }

    /// Take the oldest unit from the next nonempty sibling queue. Start after
    /// this sibling on the next fairness turn, even if it stays busy.
    fn steal_oldest(&self, ix: usize) -> Option<UnitPointer<T>> {
        let workers = self.locals.len();
        let mut next = NEXT_SIBLING.get() % workers;
        for _ in 1..workers {
            if next == ix {
                next = (next + 1) % workers;
            }
            let stolen_from = next;
            let unit = self.locals[stolen_from]
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .pop_front();
            next = (next + 1) % workers;
            if unit.is_some() {
                self.local_queued[stolen_from].fetch_sub(1, Ordering::Relaxed);
                NEXT_SIBLING.set(next);
                return unit;
            }
        }
        None
    }
    /// The next unit for worker `ix`, taken off the queues and the count.
    pub fn find(
        &self,
        ix: usize,
        fire_timers: impl FnOnce(),
        target: impl Fn(UnitPointer<T>) -> Option<usize>,
        notify: impl FnOnce(Option<usize>),
        count: impl Fn(Queue),
        #[cfg(feature = "testing")] found: impl Fn(Queue),
    ) -> Option<UnitPointer<T>> {
        // Give the injector and sibling queues separate turns in each
        // 61-turn cycle (PACK-13). Only the sibling turn needs the cursor.
        let turns_left = TURNS_LEFT.get() - 1;
        TURNS_LEFT.set(turns_left);
        if turns_left <= 0 {
            let sibling_turn = turns_left < 0;
            if sibling_turn {
                TURNS_LEFT.set(FAIR_EVERY - 1);
            }
            let ready = if self.queued.load(Ordering::SeqCst) == 0 {
                None
            } else if sibling_turn {
                self.steal_oldest(ix).map(|u| (u, Queue::Stolen))
            } else {
                self.pop_injector().map(|u| (u, Queue::Injector))
            };
            if let Some((u, from)) = ready {
                self.queued.fetch_sub(1, Ordering::SeqCst);
                // This unit may itself compute without bound, and no other
                // worker reaches this worker's private slot.
                if !self.lifo[ix].load(Ordering::Relaxed).is_null()
                    && let Some(preferred) = self.share_private(ix, &target)
                {
                    notify(preferred);
                }
                if matches!(from, Queue::Stolen) {
                    count(Queue::Stolen);
                }
                #[cfg(feature = "testing")]
                found(from);
                return Some(u);
            }
        }
        let l = self.lifo[ix].load(Ordering::Relaxed);
        if !l.is_null() {
            self.lifo[ix].store(ptr::null_mut(), Ordering::Relaxed);
            let runs = self.lifo_runs[ix].load(Ordering::Relaxed);
            if runs < LIFO_RUNS {
                self.lifo_runs[ix].store(runs + 1, Ordering::Relaxed);
                count(Queue::Private);
                #[cfg(feature = "testing")]
                found(Queue::Private);
                return Some(UnitPointer(l));
            }
            // Out of private runs. Take the slot only when this worker's
            // queue is empty, as it would come first there.
            if self.locals[ix]
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .is_empty()
            {
                self.lifo_runs[ix].store(0, Ordering::Relaxed);
                #[cfg(feature = "testing")]
                found(Queue::Private);
                return Some(UnitPointer(l));
            }
            let unit = UnitPointer(l);
            let preferred = target(unit);
            self.push(preferred.or(Some(ix)), unit);
            notify(preferred);
        }
        self.lifo_runs[ix].store(0, Ordering::Relaxed);
        if self.queued.load(Ordering::SeqCst) == 0 {
            fire_timers();
            if self.queued.load(Ordering::SeqCst) == 0 {
                return None;
            }
        }
        let taken = |u: UnitPointer<T>| {
            self.queued.fetch_sub(1, Ordering::SeqCst);
            Some(u)
        };
        if let Some(u) = self.locals[ix]
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .pop_front()
        {
            self.local_queued[ix].fetch_sub(1, Ordering::Relaxed);
            #[cfg(feature = "testing")]
            found(Queue::Local);
            return taken(u);
        }
        if let Some(u) = self.pop_injector() {
            #[cfg(feature = "testing")]
            found(Queue::Injector);
            return taken(u);
        }
        for j in 1..self.locals.len() {
            let v = (ix + j) % self.locals.len();
            if let Ok(mut q) = self.locals[v].try_lock() {
                if let Some(u) = q.pop_back() {
                    drop(q);
                    self.local_queued[v].fetch_sub(1, Ordering::Relaxed);
                    count(Queue::Stolen);
                    #[cfg(feature = "testing")]
                    found(Queue::Stolen);
                    return taken(u);
                }
            }
        }
        None
    }
}

#[cfg(feature = "unit-check")]
impl<T> WorkQueues<T> {
    pub fn checked_count(&self) -> &AtomicUsize {
        &self.queued
    }
    pub fn checked_local_queued(&self, ix: usize) -> &AtomicUsize {
        &self.local_queued[ix]
    }
    pub fn local(&self, ix: usize) -> &Mutex<VecDeque<UnitPointer<T>>> {
        &self.locals[ix]
    }
    pub fn lifo(&self, ix: usize) -> &AtomicPtr<T> {
        &self.lifo[ix]
    }
    pub fn lifo_at(&self, ix: usize) -> &AtomicU64 {
        &self.lifo_at[ix]
    }
    pub fn lifo_runs(&self, ix: usize) -> &AtomicU32 {
        &self.lifo_runs[ix]
    }
    pub fn injector(&self) -> &Mutex<VecDeque<UnitPointer<T>>> {
        &self.injector
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_busy_injector_leaves_sibling_queues_served_within_the_turn_bound() {
        for workers in [2, 4] {
            let queues = WorkQueues::new(workers);
            let units: Vec<_> = (0..workers + 2).collect();
            for (ix, unit) in units.iter().enumerate() {
                queues.push((ix < workers).then_some(ix), UnitPointer(unit));
            }

            // Only worker 0 runs. Requeue each dispatched unit. The injector
            // still holds a unit after each pop.
            let mut last_served = vec![0; workers + 1];
            let sibling_bound = 61 * (workers - 1);
            for turn in 1..=3 * sibling_bound {
                let unit = queues
                    .find(
                        0,
                        || {},
                        |_| None,
                        |_| {},
                        |_| {},
                        #[cfg(feature = "testing")]
                        |_| {},
                    )
                    .unwrap();
                let ix = units.iter().position(|u| ptr::eq(u, unit.0)).unwrap();
                queues.push((ix < workers).then_some(ix), unit);
                last_served[ix.min(workers)] = turn;

                for (ix, &last) in last_served.iter().enumerate().skip(1) {
                    let bound = if ix == workers { 61 } else { sibling_bound };
                    assert!(
                        turn - last < bound,
                        "queue {ix} in a {workers}-worker pool went {bound} turns without service"
                    );
                }
            }
        }
    }
}
