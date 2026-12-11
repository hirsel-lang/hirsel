//! Execution identity for funding domains on tied and migrating unit stacks.
#[cfg(feature = "unit-check")]
pub mod atomics;
#[cfg(not(feature = "unit-check"))]
pub use std::sync::atomic as atomics;
pub mod cross;
pub mod files;

#[cfg(feature = "sim-world")]
use std::cell::Cell;
use std::{
    ptr,
    sync::atomic::{AtomicBool, Ordering},
};

static UNTIED: AtomicBool = AtomicBool::new(false);

thread_local! {
    static THREAD: u64 = next_tied_owner();
}

#[inline]
pub fn untied() -> bool {
    UNTIED.load(Ordering::Relaxed)
}

/// # Safety
/// Call only after the scheduler has installed the pool's operations.
pub unsafe fn enable_pool() {
    UNTIED.store(true, Ordering::SeqCst);
}

pub(crate) fn disable_pool() {
    UNTIED.store(false, Ordering::SeqCst);
}

/// The schedule checker excludes the pool-mode word from its memory comparisons.
pub fn mode_address() -> usize {
    ptr::from_ref(&UNTIED).addr()
}

/// Resolve the worker's binding after each migration.
#[inline(always)]
pub fn current() -> *mut () {
    crate::worker_tls::unit()
}

/// # Safety
/// The scheduler pins the unit at this address until it clears the binding.
/// It changes the binding only on the worker stack around a switch.
#[inline(always)]
pub unsafe fn bind(unit: *mut (), key: UnitKey) {
    crate::worker_tls::bind_unit_here(unit, key.0);
}

// The network tag reserves its upper bits for the Unit slot. This leaves
// the high bit of a funding owner available for tied executions.
const _: () = assert!(hirsel_rt_reactor::RESERVED_UNIT < i32::MAX as u32);
const TIED_OWNER: u64 = 1 << 63;

fn next_tied_owner() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(TIED_OWNER);
    NEXT.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
        .unwrap_or_else(|_| crate::run_stop::stop_static(b"FundingOwners"))
}

/// Resolve funding owner from an already-fetched `UnitKey` snapshot without a second TLS read.
#[inline(always)]
pub(crate) fn funding_owner_from_key(key: UnitKey) -> u64 {
    if untied() && key != UnitKey::NONE {
        return (u64::from(key.slot()) + 1) << 32 | u64::from(key.generation());
    }
    THREAD.with(|owner| *owner)
}

/// A domain follows its Unit across workers, including while posted refunds
/// keep a retired payer alive. Tied owners survive OS thread address reuse.
#[inline(always)]
pub fn funding_owner() -> u64 {
    if untied() {
        let key = current_key();
        if key != UnitKey::NONE {
            return (u64::from(key.slot()) + 1) << 32 | u64::from(key.generation());
        }
    }
    THREAD.with(|owner| *owner)
}

#[inline(never)]
pub fn identity() -> usize {
    current().addr()
}

/// A directory slot and the incarnation that registered the wake.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct UnitKey(pub(crate) u64);

impl UnitKey {
    pub const NONE: Self = Self(u64::MAX);

    pub const fn new(slot: u32, generation: u32) -> Self {
        Self((generation as u64) << 32 | slot as u64)
    }

    pub const fn slot(self) -> u32 {
        self.0 as u32
    }

    pub const fn generation(self) -> u32 {
        (self.0 >> 32) as u32
    }
}

#[inline(always)]
pub fn current_key() -> UnitKey {
    UnitKey(crate::worker_tls::unit_key())
}

/// Wake operations installed once, before the first pool becomes visible.
pub struct Wake {
    pub unit: fn(UnitKey),
    pub stop: fn(&crate::run_stop::RunEnd),
    pub spin_peer: fn(UnitKey, &mut dyn FnMut() -> bool) -> bool,
    pub park_receiver: fn(),
}
static WAKE: std::sync::OnceLock<Wake> = std::sync::OnceLock::new();

#[cfg(feature = "sim-world")]
thread_local! {
    static SIM_WAKE: Cell<Option<&'static Wake>> = const { Cell::new(None) };
}

/// Restores the previously installed simulated `Wake` callbacks when dropped.
#[cfg(feature = "sim-world")]
pub struct SimWakeGuard {
    previous: Option<&'static Wake>,
}

#[cfg(feature = "sim-world")]
impl Drop for SimWakeGuard {
    fn drop(&mut self) {
        SIM_WAKE.set(self.previous);
    }
}

/// Install simulated `Wake` callbacks on the current thread until the guard drops.
#[cfg(feature = "sim-world")]
pub fn install_sim_wake(ops: &'static Wake) -> SimWakeGuard {
    let previous = SIM_WAKE.replace(Some(ops));
    SimWakeGuard { previous }
}

#[inline(always)]
fn active_wake() -> Option<&'static Wake> {
    #[cfg(feature = "sim-world")]
    if let Some(sim) = SIM_WAKE.get() {
        return Some(sim);
    }
    WAKE.get()
}

pub fn install_wake(ops: Wake) {
    let _ = WAKE.set(ops);
}
#[expect(clippy::unwrap_used, reason = "WAKE is installed before units run")]
pub fn wake_key(id: UnitKey) {
    (active_wake().unwrap().unit)(id);
}
pub fn wake_execution(end: &crate::run_stop::RunEnd) {
    if let Some(wake) = active_wake() {
        (wake.stop)(end);
    }
}

pub const NONE: u32 = u32::MAX;

pub mod room;

pub mod sockets;
pub mod spawn;

#[cfg(feature = "unit-check")]
pub mod checked_lock;
#[cfg(feature = "unit-check")]
pub use checked_lock::{Mutex, MutexGuard};
#[cfg(not(feature = "unit-check"))]
pub use std::sync::{Mutex, MutexGuard};

pub mod ledger;
pub mod packing;

#[expect(clippy::unwrap_used, reason = "WAKE is installed before units run")]
fn spin_peer(peer: UnitKey, ready: &mut dyn FnMut() -> bool) -> bool {
    peer != UnitKey::NONE && (active_wake().unwrap().spin_peer)(peer, ready)
}

#[expect(clippy::unwrap_used, reason = "WAKE is installed before units run")]
fn park_receiver() {
    (active_wake().unwrap().park_receiver)()
}

/// Expose the active `Wake::spin_peer` path to `hirsel-rt-sim` verification tests.
#[cfg(feature = "sim-world")]
pub fn sim_spin_peer(peer: UnitKey, ready: &mut dyn FnMut() -> bool) -> bool {
    spin_peer(peer, ready)
}

/// Expose the active `Wake::park_receiver` path to `hirsel-rt-sim` verification tests.
#[cfg(feature = "sim-world")]
pub fn sim_park_receiver() {
    park_receiver();
}

pub mod work;
