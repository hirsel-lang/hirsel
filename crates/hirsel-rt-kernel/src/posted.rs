//! Cross-unit published register (`posted.*`, CONC-15) — Baseline C `PostedRoot`.
//!
//! One 64-byte cache-line root holds a single `Shared[T]` holder pointer behind
//! a short critical section (`crate::unit::Mutex<*mut u8>`), paired with a
//! `SeqCst` atomic `version` (starts at `1`) and a plain handle refcount
//! `handles` (starts at `2`: affine `Publisher[T]` + initial `Reader[T]`).
//!
//! - `read_if_newer(r, since)` checks `version.load(SeqCst) <= since` lock-free
//!   in 1 load (zero writes, zero lock when unchanged) while preserving
//!   cross-register sequential consistency.
//! - `publish(p, take v)` swaps the `Shared[T]` pointer and stores `version`
//!   (`SeqCst`) under the short lock, then releases the superseded `Shared[T]`
//!   holder **outside** the lock (`shared::release`), matching `CONC-15` home
//!   refund timing and P1's Coverage Law.
//! - Last-handle drop releases the final `Shared[T]` holder and reclaims the
//!   64-byte root via `(*home).leads_to(&unit.ctx.port)` locally or via
//!   `Body::PostedRelease` remotely (`ArrivalLaneKey::PostedRefund` under
//!   `sim-world`).
use crate::{
    Context,
    block::{self, Block},
    tasks,
    unit::{
        Mutex,
        atomics::AtomicU64,
        ledger::{Port, PortRef},
    },
    units_lang::LangUnit,
};
use std::{
    ptr::{self, NonNull},
    sync::atomic::{Ordering, fence},
};

/// Opaque 64-byte cross-unit published register root (Baseline C).
#[repr(C, align(64))]
pub struct PostedRoot {
    /// Monotonic published version (starts at 1; incremented by 1 on each `publish`).
    /// Checked lock-free via `Ordering::SeqCst` in `read_if_newer`; updated via
    /// `Ordering::SeqCst` inside `publish` while holding `current`.
    version: AtomicU64,
    /// Live handle count (starts at 2: 1 affine `Publisher` + 1 `Reader`).
    /// No `SEALED` bit: `Publisher` is affine, so publisher drop is a plain decrement.
    handles: AtomicU64,
    /// Short critical section guarding the register's live `Shared[T]` holder pointer.
    current: Mutex<*mut u8>,
    /// Home Unit's port (1 `PortRef` pin held while root is live); null on replay stand-in.
    home: *const Port,
    /// Logical charge (`charge::POSTED_ROOT = 64`), or `0` on a replay stand-in.
    charge: u64,
    /// P1 DST `SimObjectId` raw value (`0` when `sim-world` is off or inactive).
    sim_id: u64,
    /// Padding to exact 64-byte cache line on Linux (zero false sharing).
    _pad: u64,
}

// SAFETY: `version` and `handles` are atomic, `current` is synchronized by
// `crate::unit::Mutex`, and `home` is a pinned `PortRef` (`Sync`).
unsafe impl Send for PostedRoot {}
// SAFETY: as above.
unsafe impl Sync for PostedRoot {}

#[cfg(all(not(feature = "unit-check"), target_pointer_width = "64"))]
const _: () = assert!(size_of::<PostedRoot>() == hirsel_core_layout::charge::POSTED_ROOT as usize);

/// Multi-word return for `hirsel_core_posted_new` (null handles indicate `Capacity`).
#[repr(C)]
pub struct PostedNew {
    pub publisher: *mut PostedRoot,
    pub reader: *mut PostedRoot,
    pub available: u64,
}

/// Multi-word return for `hirsel_core_posted_read` / `hirsel_core_posted_read_if_newer`.
/// `version == 0` and null `node` denote `None` for `read_if_newer`.
#[repr(C)]
pub struct PostedSnapshot {
    pub version: u64,
    pub node: *mut u8,
}

/// Stage-1 `G-134` fail-closed recording guard: zero code when `record` is off;
/// when `record` is on, cuts/refuses strictly when `live.recording() || live.replaying()`.
#[inline(always)]
fn record_guard() {
    #[cfg(feature = "record")]
    crate::recording::units::posted_guard(crate::tasks::running::current_group());
}

/// Admit a 64-byte `PostedRoot` holding `first` (version 1) and return its unique
/// `Publisher[T]` and initial `Reader[T]`. On `Capacity` refusal, leaves `first`
/// untouched and returns null pointers with `available`.
/// # Safety
/// Live task context and live `Shared[T]` node pointer; transfers `first` only on success.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_posted_new(
    context: *mut Context,
    first: *mut u8,
) -> PostedNew {
    record_guard();
    // SAFETY: live task context; `first` is transferred only if admission succeeds.
    unsafe {
        let charge = hirsel_core_layout::charge::POSTED_ROOT;
        let block = match Block::new(
            &*context,
            Some(charge),
            size_of::<PostedRoot>(),
            align_of::<PostedRoot>(),
        ) {
            Ok(block) => block,
            Err(error) => {
                return PostedNew {
                    publisher: ptr::null_mut(),
                    reader: ptr::null_mut(),
                    available: error.available,
                };
            }
        };
        let unit = &mut *tasks::lang_unit();
        let root = block
            .into_raw_with(charge, abandon)
            .as_ptr()
            .cast::<PostedRoot>();
        #[cfg(feature = "sim-world")]
        let sim_id = if crate::sim_hooks::is_active() {
            crate::sim_hooks::on_register_new(root.addr()).0
        } else {
            0
        };
        #[cfg(not(feature = "sim-world"))]
        let sim_id = 0;
        root.write(PostedRoot {
            version: AtomicU64::new(1),
            handles: AtomicU64::new(2),
            current: Mutex::new(first),
            home: unit.ctx.port.clone().into_raw(),
            charge,
            sim_id,
            _pad: 0,
        });
        unit.home_node(root.addr(), charge);
        PostedNew {
            publisher: root,
            reader: root,
            available: 0,
        }
    }
}

/// After all Units leave (e.g. early `RunStop`), release the native port pin
/// and free the root block without entering guest code.
unsafe fn abandon(base: NonNull<u8>, charge: u64) {
    // SAFETY: `base` is an abandoned `PostedRoot` block.
    unsafe {
        let root = base.cast::<PostedRoot>().as_ptr();
        let home = (*root).home;
        ptr::drop_in_place(&raw mut (*root).current);
        if !home.is_null() {
            drop(PortRef::from_raw(home));
        }
        block::free(base, charge);
    }
}

/// Clone a `Reader[T]` handle. Admits nothing and cannot fail.
/// Handle count past `u64::MAX` stops the run with `PostedHandles`.
/// # Safety
/// Live `Reader[T]` root pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_posted_reader(root: *mut PostedRoot) -> *mut PostedRoot {
    record_guard();
    // SAFETY: the caller's live `Reader[T]` pins `root`.
    let handles = unsafe { &(*root).handles };
    // Relaxed suffices: the new handle reaches another thread only through a
    // crossing, which synchronizes.
    if handles.fetch_add(1, Ordering::Relaxed) == u64::MAX {
        crate::run_stop::stop_static(b"PostedHandles");
    }
    root
}

/// Install `node` as the current snapshot, release the previous `Shared[T]` holder
/// outside the lock, and return the new version (`prev + 1`).
/// Version count past `u64::MAX` stops the run with `PostedVersions`.
/// # Safety
/// Live task context, live `Publisher[T]` root pointer, and transferred `Shared[T]` node pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_posted_publish(
    context: *mut Context,
    root: *mut PostedRoot,
    node: *mut u8,
) -> u64 {
    record_guard();
    // SAFETY: live task context, live affine `Publisher[T]` pinning `root`,
    // and transferred `Shared[T]` holder `node`.
    unsafe {
        #[cfg(feature = "sim-world")]
        let sim_id = if crate::sim_hooks::is_active() {
            let id = crate::sim_hooks::SimObjectId((*root).sim_id);
            crate::sim_hooks::on_register_publish(id, crate::sim_hooks::CrossingPhase::Before);
            Some(id)
        } else {
            None
        };
        let (new_ver, old_node) = {
            let mut cur = (*root)
                .current
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            // Single writer (`Publisher[T]` is affine) and `cur` lock is held.
            let old_ver = (*root).version.load(Ordering::Relaxed);
            let new_ver = old_ver
                .checked_add(1)
                .unwrap_or_else(|| crate::run_stop::stop_static(b"PostedVersions"));
            let old_node = std::mem::replace(&mut *cur, node);
            // LINEARIZATION POINT: visible to lock-free `read_if_newer` via `SeqCst`
            // and serialized with `read` via `current`.
            (*root).version.store(new_ver, Ordering::SeqCst);
            (new_ver, old_node)
        };
        // Release superseded holder OUTSIDE the lock, directly in `publish`.
        let unit = &mut *tasks::lang_unit();
        crate::shared::release(unit, context, old_node);
        #[cfg(feature = "sim-world")]
        if let Some(id) = sim_id {
            crate::sim_hooks::on_register_publish(id, crate::sim_hooks::CrossingPhase::After);
        }
        new_ver
    }
}

#[inline]
unsafe fn read_impl(root: &PostedRoot, since: u64) -> PostedSnapshot {
    // Fast-check for `read_if_newer`: 1 `SeqCst` load, 0 writes, 0 lock.
    if since != 0 && root.version.load(Ordering::SeqCst) <= since {
        return PostedSnapshot {
            version: 0,
            node: ptr::null_mut(),
        };
    }
    // Short critical section: hold lock ONLY across `version` load + `shared_share`.
    let cur = root
        .current
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let version = root.version.load(Ordering::SeqCst);
    if since != 0 && version <= since {
        return PostedSnapshot {
            version: 0,
            node: ptr::null_mut(),
        };
    }
    let node = *cur;
    // SAFETY: holding `cur` borrows the register's live `Shared[T]` holder.
    unsafe { crate::shared::hirsel_core_shared_share(node) };
    PostedSnapshot { version, node }
}

/// Acquire a linearizable snapshot of the current version and a retained `Shared[T]` holder.
/// # Safety
/// Live `Reader[T]` root pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_posted_read(root: *mut PostedRoot) -> PostedSnapshot {
    record_guard();
    // SAFETY: caller's live `Reader[T]` pins `root`.
    unsafe {
        let r = &*root;
        #[cfg(feature = "sim-world")]
        let sim_id = if crate::sim_hooks::is_active() {
            let id = crate::sim_hooks::SimObjectId(r.sim_id);
            crate::sim_hooks::on_register_read(id, crate::sim_hooks::CrossingPhase::Before);
            Some(id)
        } else {
            None
        };
        let snap = read_impl(r, 0);
        #[cfg(feature = "sim-world")]
        if let Some(id) = sim_id {
            crate::sim_hooks::on_register_read(id, crate::sim_hooks::CrossingPhase::After);
        }
        snap
    }
}

/// Acquire the current snapshot only if `current_version > since`; returns
/// `{ version: 0, node: null }` (`None`) otherwise.
/// # Safety
/// Live `Reader[T]` root pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_posted_read_if_newer(
    root: *mut PostedRoot,
    since: u64,
) -> PostedSnapshot {
    record_guard();
    // SAFETY: caller's live `Reader[T]` pins `root`.
    unsafe {
        let r = &*root;
        #[cfg(feature = "sim-world")]
        let sim_id = if crate::sim_hooks::is_active() {
            let id = crate::sim_hooks::SimObjectId(r.sim_id);
            crate::sim_hooks::on_register_read(id, crate::sim_hooks::CrossingPhase::Before);
            Some(id)
        } else {
            None
        };
        let snap = read_impl(r, since);
        #[cfg(feature = "sim-world")]
        if let Some(id) = sim_id {
            crate::sim_hooks::on_register_read(id, crate::sim_hooks::CrossingPhase::After);
        }
        snap
    }
}

/// Drop a `Publisher[T]` handle.
/// # Safety
/// Live task context and transferred `Publisher[T]` root pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_posted_publisher_drop(
    context: *mut Context,
    root: *mut PostedRoot,
) {
    // SAFETY: caller transfers a live Publisher handle; a running task pins its unit.
    unsafe { drop_handle_in_unit(&mut *tasks::lang_unit(), context, root) };
}

/// Drop a `Reader[T]` handle.
/// # Safety
/// Live task context and transferred `Reader[T]` root pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_posted_reader_drop(
    context: *mut Context,
    root: *mut PostedRoot,
) {
    // SAFETY: caller transfers a live Reader handle; a running task pins its unit.
    unsafe { drop_handle_in_unit(&mut *tasks::lang_unit(), context, root) };
}

/// Drop one `Publisher[T]` or `Reader[T]` handle in `unit`.
/// # Safety
/// The caller transfers one live handle to `root`, holds `unit`'s commit, and
/// `context` is the running task's or null.
pub(crate) unsafe fn drop_handle_in_unit(
    unit: &mut LangUnit,
    context: *mut Context,
    root: *mut PostedRoot,
) {
    // SAFETY: by the contract.
    unsafe {
        #[cfg(feature = "record")]
        if (*root).home.is_null() {
            clean_stand_in(root);
            return;
        }
        #[cfg(feature = "sim-world")]
        let crossed_id = if crate::sim_hooks::is_active() {
            let r = &*root;
            let crossed = r.handles.load(Ordering::Acquire) > 1
                || (!r.home.is_null() && !(*r.home).leads_to(&unit.ctx.port));
            if crossed {
                let id = crate::sim_hooks::SimObjectId(r.sim_id);
                crate::sim_hooks::on_register_last_release(
                    id,
                    crate::sim_hooks::CrossingPhase::Before,
                );
                Some(id)
            } else {
                None
            }
        } else {
            None
        };
        if last(root) {
            let remote = release_last(unit, context, root);
            #[cfg(feature = "sim-world")]
            if remote && let Some(id) = crossed_id {
                crate::sim_hooks::on_register_last_release(
                    id,
                    crate::sim_hooks::CrossingPhase::After,
                );
            }
            #[cfg(not(feature = "sim-world"))]
            let _ = remote;
        }
    }
}

/// Decrement `handles`; returns `true` for the last handle, which then owns `root`.
unsafe fn last(root: *mut PostedRoot) -> bool {
    // SAFETY: the handle pins `root` until this decrement.
    unsafe {
        if (*root).handles.fetch_sub(1, Ordering::Release) != 1 {
            return false;
        }
    }
    // Every other handle's accesses happen before final reclamation.
    fence(Ordering::Acquire);
    true
}

/// Final handle dropped: release the held `Shared[T]` payload outside the lock,
/// then reclaim the 64-byte root locally if `(*home).leads_to(&unit.ctx.port)`
/// or post `Body::PostedRelease` to `home` otherwise. Returns `true` if posted remotely.
unsafe fn release_last(unit: &mut LangUnit, context: *mut Context, root: *mut PostedRoot) -> bool {
    // SAFETY: `last(root)` established exclusive ownership of `root`.
    unsafe {
        let node = {
            let mut cur = (*root)
                .current
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            std::mem::replace(&mut *cur, ptr::null_mut())
        };
        if !node.is_null() {
            crate::shared::release(unit, context, node);
        }
        let home = (*root).home;
        if (*home).leads_to(&unit.ctx.port) {
            clean(unit, context, root);
            false
        } else {
            (*home).release_posted(root.addr());
            true
        }
    }
}

/// Clean and refund a `PostedRoot` whose last handle release reached home (or
/// home's owner once home has ended, via `Took::PostedRelease`).
/// # Safety
/// `unit` owns `root` exclusively and holds its commit; `context` is the
/// running task's or null between tasks.
pub(crate) unsafe fn clean(unit: &mut LangUnit, context: *mut Context, root: *mut PostedRoot) {
    // SAFETY: exclusive ownership of `root` and its live 64-byte block.
    unsafe {
        let home = (*root).home;
        let charge = (*root).charge;
        ptr::drop_in_place(&raw mut (*root).current);
        free(context, root.cast(), charge);
        drop(PortRef::from_raw(home));
        // Home's own root, or a survivor of an ended home helper.
        unit.release_node(root.addr());
        #[cfg(feature = "sim-world")]
        crate::sim_hooks::unregister_object(root.addr());
    }
}

/// Free a block in this unit: through the running task's ordered path, or
/// at the unit between tasks, as a held charge is.
unsafe fn free(context: *mut Context, p: *mut u8, charge: u64) {
    // SAFETY: the caller owns the live block and its exact charge.
    unsafe {
        let p = NonNull::new_unchecked(p);
        if context.is_null() {
            Block::from_raw(p, charge).refund_at_unit();
        } else {
            block::free_in(&*context, p, charge);
        }
    }
}

/// Release a replay stand-in `Posted` handle that departed a replaying unit.
/// # Safety
/// `root` is null or a live `PostedRoot` pointer.
#[cfg(feature = "record")]
pub(crate) unsafe fn drop_stand_in(root: *mut PostedRoot) {
    // SAFETY: by the contract.
    unsafe {
        if !root.is_null() && (*root).home.is_null() {
            clean_stand_in(root);
        }
    }
}

/// Decrement and free an uncharged replay stand-in `PostedRoot`.
#[cfg(feature = "record")]
unsafe fn clean_stand_in(root: *mut PostedRoot) {
    use std::alloc::{Layout, dealloc};
    // SAFETY: `root` is an uncharged stand-in (`home.is_null()`), exclusively owned once `last`.
    unsafe {
        if !last(root) {
            return;
        }
        let node = {
            let mut cur = (*root)
                .current
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            std::mem::replace(&mut *cur, ptr::null_mut())
        };
        if !node.is_null() {
            crate::shared::drop_stand_in(node);
        }
        ptr::drop_in_place(root);
        dealloc(root.cast(), Layout::new::<PostedRoot>());
    }
}

#[cfg(test)]
#[path = "posted_tests.rs"]
mod tests;
