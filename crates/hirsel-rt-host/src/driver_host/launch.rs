//! One launch, one owner (DRV-4 2-3).
//!
//! A start is one call of one compiled root: an export, or for a paired
//! primary its launch thunk, which calls the producer and moves its value into
//! the primary inside guest code. The host installs stop handling before the
//! call. A stop before it skips the call; a stop during it is latched once for
//! the root, which reaches its next cancellation point wherever it is, in the
//! producer or the primary. Readiness is published only by the root's admitted
//! ready transition, never by a return. Host pins are released exactly once on
//! every exit, including a panic in the call.

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Pending,
    Running,
    Finished,
}

#[derive(Debug)]
struct State {
    phase: Phase,
    stop: bool,
    delivered: bool,
    ready: bool,
}

/// The stop and readiness state of one launch.
#[derive(Debug)]
pub struct LaunchCell {
    state: Mutex<State>,
    wake: Condvar,
}

impl Default for LaunchCell {
    fn default() -> Self {
        Self {
            state: Mutex::new(State {
                phase: Phase::Pending,
                stop: false,
                delivered: false,
                ready: false,
            }),
            wake: Condvar::new(),
        }
    }
}

/// Where a stop request went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopRoute {
    /// Before the call: the root never runs.
    Skip,
    /// During the call: latched for the root.
    Root,
    /// A stop was already requested; this one adds nothing.
    Repeated,
    /// The launch has finished.
    Finished,
}

impl LaunchCell {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Request a stop.
    pub fn stop(&self) -> StopRoute {
        let mut state = self.lock();
        let route = match (state.phase, state.stop) {
            (Phase::Finished, _) => return StopRoute::Finished,
            (_, true) => return StopRoute::Repeated,
            (Phase::Pending, false) => StopRoute::Skip,
            (Phase::Running, false) => StopRoute::Root,
        };
        state.stop = true;
        self.wake.notify_all();
        route
    }

    /// Wake a [`RootControl::wait`] to re-check its condition.
    pub fn notify(&self) {
        let _state = self.lock();
        self.wake.notify_all();
    }

    /// Whether the admitted ready transition has been published.
    pub fn is_ready(&self) -> bool {
        self.lock().ready
    }
}

/// The host's view of the running root: it owns shutdown during the call.
pub struct RootControl<'a> {
    cell: &'a LaunchCell,
}

impl RootControl<'_> {
    /// Take a latched stop. Each stop is delivered once.
    pub fn take_stop(&self) -> bool {
        let mut state = self.cell.lock();
        if state.stop && !state.delivered {
            state.delivered = true;
            return true;
        }
        false
    }

    /// Block until a stop not yet delivered arrives, taking it, or `done` holds.
    /// A root that runs elsewhere is waited for here; whoever changes `done`'s
    /// inputs calls [`LaunchCell::notify`].
    pub fn wait(&self, mut done: impl FnMut() -> bool) -> Woke {
        let mut state = self.cell.lock();
        loop {
            if state.stop && !state.delivered {
                state.delivered = true;
                return Woke::Stop;
            }
            if done() {
                return Woke::Done;
            }
            state = self
                .cell
                .wake
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// The provider's admitted ready transition. Published at most once, and
    /// never once a stop is latched.
    pub fn ready(&self) -> bool {
        let mut state = self.cell.lock();
        if state.phase != Phase::Running || state.stop || state.ready {
            return false;
        }
        state.ready = true;
        true
    }
}

/// Why [`RootControl::wait`] returned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Woke {
    /// A latched stop, delivered to this call alone.
    Stop,
    Done,
}

/// Host pins held for one launch, released exactly once when dropped.
pub struct Pins(Option<Box<dyn FnOnce() + Send>>);

impl Pins {
    pub fn new(release: impl FnOnce() + Send + 'static) -> Self {
        Self(Some(Box::new(release)))
    }
}

impl Drop for Pins {
    fn drop(&mut self) {
        if let Some(release) = self.0.take() {
            release();
        }
    }
}

/// The result of one launch.
#[derive(Debug, PartialEq, Eq)]
pub enum LaunchOutcome<E> {
    /// A stop arrived before the call. Neither readiness nor guest code.
    Cancelled,
    /// The root ran and returned: a producer error, the primary's result, or
    /// an export's.
    Finished(Result<(), E>),
}

/// Run one start: the single call of its compiled root.
pub fn run_launch<E>(
    cell: &LaunchCell,
    pins: Pins,
    root: impl FnOnce(&RootControl<'_>) -> Result<(), E>,
) -> LaunchOutcome<E> {
    let _pins = pins;
    {
        let mut state = cell.lock();
        if state.stop {
            state.phase = Phase::Finished;
            return LaunchOutcome::Cancelled;
        }
        state.phase = Phase::Running;
    }
    let finish = Finish(cell);
    let result = root(&RootControl { cell });
    drop(finish);
    LaunchOutcome::Finished(result)
}

/// Marks the launch finished on every exit of the call, including unwinding.
struct Finish<'a>(&'a LaunchCell);

impl Drop for Finish<'_> {
    fn drop(&mut self) {
        self.0.lock().phase = Phase::Finished;
        self.0.wake.notify_all();
    }
}
