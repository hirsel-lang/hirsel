//! Pool callbacks: the tied scheduler reaches the unit pool only through
//! these, so an executable that never enables the pool keeps none of it.
use super::host_calls::{HostCall, run_off_slot, run_off_slot_charged};
use super::{Pool, Ready, SharedMemory, park_unit, reply, wake_unit, yield_unit_if_needed};
use crate::{run_stop::Stop, unit::ledger::charge::Held};
use std::sync::{Arc, OnceLock};

pub(super) static POOL: std::sync::Mutex<Option<Arc<Pool>>> = std::sync::Mutex::new(None);

pub(super) fn installed_pool() -> Option<Arc<Pool>> {
    POOL.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

/// Borrow the installed `Pool` without touching the global `POOL` mutex or
/// cloning `Arc<Pool>` when called on a pool worker thread.
#[inline(always)]
pub(super) fn with_installed_pool<R>(f: impl FnOnce(&Pool) -> R) -> Option<R> {
    let ptr = crate::worker_tls::pool_ptr();
    if !ptr.is_null() {
        // SAFETY: `run_slot` installs this pointer for the worker's lifetime and
        // `JoinWorkers` joins every worker before `Installation::drop` frees `Pool`.
        return Some(f(unsafe { &*ptr.cast::<Pool>() }));
    }
    installed_pool().map(|p| f(&p))
}

#[inline(always)]
#[expect(clippy::expect_used, reason = "a running Unit has its pool")]
pub(super) fn with_pool<R>(f: impl FnOnce(&Pool) -> R) -> R {
    with_installed_pool(f).expect("running Unit pool")
}

#[expect(clippy::expect_used, reason = "a running Unit has its pool")]
pub fn pool() -> Arc<Pool> {
    installed_pool().expect("running Unit pool")
}
pub fn memory() -> Option<Arc<dyn SharedMemory>> {
    super::untied().then(|| (pool_hooks().memory)()).flatten()
}

fn pool_memory() -> Option<Arc<dyn SharedMemory>> {
    with_installed_pool(|p| {
        (!p.stop.load(std::sync::atomic::Ordering::Acquire))
            .then(|| p.memory.clone() as Arc<dyn SharedMemory>)
    })
    .flatten()
}

fn pool_heap() -> std::sync::Arc<crate::task_heap::Heap> {
    // SAFETY: the caller is executing this Unit's turn.
    unsafe { (*super::cur()).local() }
        .heap
        .get_or_init(crate::task_heap::executing::new_heap)
        .clone()
}

fn pool_alone() -> *const crate::tasks::Alone {
    // SAFETY: the caller holds the running Unit through its callback.
    unsafe { (*super::cur()).local() }
        .alone
        .get_or_init(|| crate::tasks::Alone::new(crate::unit::current_key()))
}

fn pool_abandon_charged_call() {
    // SAFETY: only the current Unit may tear down its guest stacks.
    if let Some(unit) = unsafe { super::cur().as_ref() }
        && let Some(call) = unit.take_charged_call()
    {
        with_pool(|p| call.abandon(p));
    }
}

pub struct PoolHooks {
    pub(super) memory: fn() -> Option<Arc<dyn SharedMemory>>,
    pub(super) heap: fn() -> std::sync::Arc<crate::task_heap::Heap>,
    pub(super) alone: fn() -> *const crate::tasks::Alone,
    pub(super) park: fn(Option<u64>),
    pub(super) maybe_yield: fn(),
    pub(super) off_slot: fn(HostCall, &mut (dyn FnMut() + Send)) -> bool,
    pub(super) off_slot_charged: fn(Held, &mut (dyn FnMut() + Send)) -> Result<(), Stop>,
    pub(super) abandon_charged_call: fn(),
    pub(super) has_ready: fn() -> bool,
    pub(super) take_ready: fn(&mut dyn FnMut(u64, Ready)),
    pub(super) file_poller: fn() -> Option<Arc<hirsel_rt_reactor::Poller>>,
    pub(super) file_request: unsafe fn(hirsel_rt_reactor::FileEntry) -> std::io::Result<i32>,
}

/// Simulator overrides for `PoolHooks` installed on the single simulated worker thread.
#[cfg(feature = "sim-world")]
#[derive(Clone, Copy)]
pub struct SimPoolHooks {
    pub park: fn(Option<u64>),
    pub maybe_yield: fn(),
    pub has_ready: fn() -> bool,
    pub take_ready: fn(&mut dyn FnMut(u64, Ready)),
}

#[cfg(feature = "sim-world")]
fn sim_off_slot(_class: HostCall, _call: &mut (dyn FnMut() + Send)) -> bool {
    // Run inline on the single simulated worker; zero Helpers OS threads.
    false
}

#[cfg(feature = "sim-world")]
fn sim_off_slot_charged(charge: Held, call: &mut (dyn FnMut() + Send)) -> Result<(), Stop> {
    if !crate::run_stop::is_ended() {
        call();
    }
    drop(charge);
    Ok(())
}

#[cfg(feature = "sim-world")]
impl PoolHooks {
    /// Construct a `PoolHooks` table that routes scheduling and readiness callbacks
    /// to the simulator while running host calls inline with zero helper threads.
    pub const fn for_sim(sim: SimPoolHooks) -> Self {
        Self {
            memory: pool_memory,
            heap: pool_heap,
            alone: pool_alone,
            park: sim.park,
            maybe_yield: sim.maybe_yield,
            off_slot: sim_off_slot,
            off_slot_charged: sim_off_slot_charged,
            abandon_charged_call: pool_abandon_charged_call,
            has_ready: sim.has_ready,
            take_ready: sim.take_ready,
            file_poller: reply::current_file_poller,
            file_request: reply::file_request_pool,
        }
    }
}

static POOL_HOOKS: OnceLock<PoolHooks> = OnceLock::new();

#[cfg(feature = "sim-world")]
thread_local! {
    static SIM_POOL_HOOKS: std::cell::Cell<Option<&'static PoolHooks>> = const { std::cell::Cell::new(None) };
}

/// Restores the previously installed simulated `PoolHooks` when dropped.
#[cfg(feature = "sim-world")]
pub struct SimPoolHooksGuard {
    previous: Option<&'static PoolHooks>,
}

#[cfg(feature = "sim-world")]
impl Drop for SimPoolHooksGuard {
    fn drop(&mut self) {
        SIM_POOL_HOOKS.set(self.previous);
    }
}

/// Install simulated `PoolHooks` on the current thread until the guard drops.
#[cfg(feature = "sim-world")]
pub fn install_sim_pool_hooks(hooks: &'static PoolHooks) -> SimPoolHooksGuard {
    let previous = SIM_POOL_HOOKS.replace(Some(hooks));
    SimPoolHooksGuard { previous }
}

pub fn install_pool(pool: Pool) -> Result<(), String> {
    let _ = POOL_HOOKS.set(PoolHooks {
        memory: pool_memory,
        heap: pool_heap,
        alone: pool_alone,
        park: park_unit,
        maybe_yield: yield_unit_if_needed,
        off_slot: run_off_slot,
        off_slot_charged: run_off_slot_charged,
        abandon_charged_call: pool_abandon_charged_call,
        has_ready: super::poll::has_ready,
        take_ready: super::poll::take_ready,
        file_poller: reply::current_file_poller,
        file_request: reply::file_request_pool,
    });
    crate::extent::install_stock(|| {
        pool_memory().map(|memory| memory as Arc<dyn crate::extent::HeapStock>)
    });
    crate::unit::install_wake(crate::unit::Wake {
        unit: wake_unit,
        spin_peer: |key, ready| super::spin_connection(key, ready),
        park_receiver: || park_unit(None),
        stop: super::host_calls::wake_execution,
    });
    // Publish the stop callback before the pool can be observed by another thread.
    let mut slot = POOL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if slot.is_some() {
        return Err("untied pool already installed".into());
    }
    pool.pollers.publish();
    *slot = Some(Arc::new(pool));
    Ok(())
}

// A launcher installs these callbacks before any worker starts. A tied
// scheduler does not name the pool's records or queues through its wait path.
#[expect(clippy::unwrap_used, reason = "launch installs the hooks")]
pub fn pool_hooks() -> &'static PoolHooks {
    #[cfg(feature = "sim-world")]
    if let Some(sim) = SIM_POOL_HOOKS.get() {
        return sim;
    }
    POOL_HOOKS.get().unwrap()
}

pub fn has_xready() -> bool {
    (pool_hooks().has_ready)()
}

pub fn take_xready(mut each: impl FnMut(u64, Ready)) {
    (pool_hooks().take_ready)(&mut each);
}

/// The stacks the tied scheduler shares with the installed unit pool.
pub struct PoolStacks;
pub type Stock = crate::fiber::stock::Stock<PoolStacks>;

impl crate::fiber::stock::PoolStacks for PoolStacks {
    #[inline]
    fn memory() -> Option<Arc<dyn crate::fiber::stock::StackStock>> {
        super::memory().map(|memory| memory as _)
    }
}

/// Drain a borrowed helper before releasing the task stacks of a stopped run.
pub(crate) fn abandon_charged_call() {
    if super::untied() {
        (pool_hooks().abandon_charged_call)();
    }
}

/// Serializes unit tests that install the process-global untied pool in-process
/// (instead of isolating in a child process).
#[cfg(test)]
pub(crate) static TEST_POOL_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
