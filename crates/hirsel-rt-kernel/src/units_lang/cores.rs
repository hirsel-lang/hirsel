//! `Cores` owned non-`cross` entry grant and `task.spawn_unit_on` (CAP-4, CAP-7, CONC-15).
//!
//! Each `Cores` handle is a `*const CoresNode` created via `Rc::into_raw`.
//! Because `Cores` is `!cross` and `!shareable`, every handle in a budget tree
//! lives strictly within its owning Unit's single-threaded scheduler commit;
//! `Rc` + `Cell` suffices with zero atomic overhead.
use super::*;
use std::cell::Cell;
use std::rc::Rc;

/// One node in a Unit's `Cores` budget tree.
pub struct CoresNode {
    parent: Option<Rc<CoresNode>>,
    available: Cell<u32>,
    alive: Cell<bool>,
    charge: Cell<Option<Held>>,
}

const _: () = {
    assert!(charge::CORES_HANDLE == 64);
    assert!(2 * size_of::<usize>() + size_of::<CoresNode>() <= charge::CORES_HANDLE as usize);
};

/// Core loan held by an active `spawn_unit_on` helper until `consume`.
pub(super) struct CoreLoan {
    lender: Rc<CoresNode>,
    pub(super) shard: Option<usize>,
}

/// Owns the root from which the entry borrows its `Cores` grant.
pub struct CoresRoot(*const CoresNode);

impl CoresRoot {
    pub fn new(available: u32) -> Self {
        Self(root_new(available))
    }

    pub fn word(&self) -> u64 {
        self.0 as u64
    }
}

impl Drop for CoresRoot {
    fn drop(&mut self) {
        // SAFETY: this guard owns the root handle.
        unsafe { root_drop(self.0) };
    }
}

/// Multi-word C-ABI return for `hirsel_core_cores_split` (`cores == null` => `Capacity`).
#[repr(C)]
pub struct CoresSplit {
    pub cores: *const CoresNode,
    pub requested: u64,
    pub available: u64,
}

/// Allocate a root `Cores` node for an entry grant (uncharged, `parent: None`).
pub fn root_new(available: u32) -> *const CoresNode {
    Rc::into_raw(Rc::new(CoresNode {
        parent: None,
        available: Cell::new(available),
        alive: Cell::new(true),
        charge: Cell::new(None),
    }))
}

/// Release a root `Cores` node created by `root_new` when the owning run ends.
///
/// # Safety
/// `cores` must be a live root handle from `root_new` not previously released.
pub unsafe fn root_drop(cores: *const CoresNode) {
    if !cores.is_null() {
        // SAFETY: caller transfers ownership of the root Rc handle.
        let node = unsafe { Rc::from_raw(cores) };
        node.alive.set(false);
        drop(node.charge.take());
        drop(node);
    }
}

/// C helper to construct a root `Cores` node in native test harnesses.
#[unsafe(no_mangle)]
pub extern "C" fn hirsel_core_test_cores_root_new(available: u32) -> *const CoresNode {
    root_new(available)
}

/// C helper to release a root `Cores` node in native test harnesses.
///
/// # Safety
/// `cores` must be a live handle from `hirsel_core_test_cores_root_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_test_cores_root_drop(cores: *const CoresNode) {
    // SAFETY: forwarded to `root_drop`.
    unsafe { root_drop(cores) }
}

fn refund_to_live_ancestor(mut cur: Option<&CoresNode>, amount: u32) {
    while let Some(node) = cur {
        if node.alive.get() {
            let next = node
                .available
                .get()
                .checked_add(amount)
                .unwrap_or_else(|| stop_static(b"CoresOverflow"));
            node.available.set(next);
            return;
        }
        cur = node.parent.as_deref();
    }
}

pub(super) fn refund_loan(u: &mut LangUnit, key: usize) {
    let Some(ops) = u.ctx.lang_operations_mut() else {
        return;
    };
    let Some(loans) = ops.core_loans.as_mut() else {
        return;
    };
    let loan = loans.remove(&key);
    if loans.is_empty() {
        ops.core_loans = None;
        if ops.spawn_layout.is_none() && ops.sends.is_none() && ops.charges.is_none() {
            u.ctx.rare().operations = None;
        }
    }
    if let Some(loan) = loan {
        if let Some(shard) = loan.shard {
            crate::units::release_dedicated_shard(shard);
        }
        refund_to_live_ancestor(Some(&loan.lender), 1);
    }
}

pub(super) unsafe fn take_core(cores: *const CoresNode, replaying: bool) -> CoreLoan {
    // SAFETY: `cores` is a live `Rc<CoresNode>` owned by the running Unit and checked >= 1.
    unsafe {
        let node = &*cores;
        let avail = node.available.get();
        debug_assert!(avail >= 1);
        node.available.set(avail - 1);
        Rc::increment_strong_count(cores);
        let shard = if replaying
            || crate::sim_hooks::is_active()
            || crate::units::dedicated_shard_count() == 0
        {
            None
        } else {
            // Every live core loan on this run has a shard, admitted at launch.
            Some(
                crate::units::acquire_dedicated_shard()
                    .unwrap_or_else(|| stop_static(b"CoresShardUnavailable")),
            )
        };
        CoreLoan {
            lender: Rc::from_raw(cores),
            shard,
        }
    }
}

/// `cores.available(c) -> u32`: pure single-Unit read of unlent cores.
///
/// # Safety
/// `cores` is a live `Cores` handle borrowed for this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_cores_available(cores: *const CoresNode) -> u32 {
    // SAFETY: the borrow pins `cores` for the duration of the call.
    unsafe { (*cores).available.get() }
}

/// `cores.split(c, n) -> Result[Cores, Capacity]`: attenuate `c` by `n` unlent cores.
///
/// # Safety
/// Live task `context` and live `cores` handle borrowed for this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_cores_split(
    context: *mut Context,
    cores: *const CoresNode,
    n: u32,
) -> CoresSplit {
    // SAFETY: the caller owns `context` and borrows `cores`.
    unsafe {
        let node = &*cores;
        let avail = node.available.get();
        if avail < n {
            return CoresSplit {
                cores: ptr::null(),
                requested: u64::from(n),
                available: u64::from(avail),
            };
        }
        let held = match Held::admit(&*context, charge::CORES_HANDLE) {
            Ok(h) => h,
            Err(e) => {
                return CoresSplit {
                    cores: ptr::null(),
                    requested: e.requested,
                    available: e.available,
                };
            }
        };
        node.available.set(avail - n);
        Rc::increment_strong_count(cores);
        let parent = Rc::from_raw(cores);
        let child = Rc::new(CoresNode {
            parent: Some(parent),
            available: Cell::new(n),
            alive: Cell::new(true),
            charge: Cell::new(Some(held)),
        });
        CoresSplit {
            cores: Rc::into_raw(child),
            requested: 0,
            available: 0,
        }
    }
}

/// Drop an owned `Cores` resource (split handle): refund `charge::CORES_HANDLE` bytes
/// and return unlent remainder to nearest live ancestor.
///
/// # Safety
/// Transfers ownership of an owned `Cores` handle from `hirsel_core_cores_split`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_cores_drop(_context: *mut Context, cores: *const CoresNode) {
    if cores.is_null() {
        return;
    }
    // SAFETY: caller transfers ownership of the handle created by `Rc::into_raw`.
    unsafe {
        let node = Rc::from_raw(cores);
        node.alive.set(false);
        drop(node.charge.take());
        let rem = node.available.replace(0);
        if rem > 0 {
            refund_to_live_ancestor(node.parent.as_deref(), rem);
        }
        drop(node);
    }
}

/// `task.spawn_unit_on(tasks, cores, bytes n, take x, f)`.
///
/// A helper uses its leased shard when the live pool has dedicated shards.
///
/// # Safety
/// As `hirsel_core_spawn_unit`; `cores` is a live `Cores` handle borrowed for this call.
#[allow(clippy::too_many_arguments)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_spawn_unit_on(
    context: *mut Context,
    tasks: u64,
    cores: *const CoresNode,
    n: u64,
    input: *mut u8,
    entry: *const SpawnEntry,
    site: u64,
) -> SpawnUnit {
    // SAFETY: caller owns `context` and `input`, and borrows `cores`.
    unsafe {
        if (*cores).available.get() < 1 {
            return SpawnUnit {
                task: ptr::null_mut(),
                requested: 1,
                available: 0,
                status: 0,
            };
        }
        spawn_unit_inner(context, tasks, n, input, entry, site, Some(cores))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        causes, context,
        tasks::{
            self, SchedulerProvider, hirsel_core_join, hirsel_core_try_join,
            layout::{TaskLayout, ValueLayout},
            run_root,
        },
        unit::{cross::Cross, spawn::SpawnEntry},
    };
    use hirsel_core_layout::charge;

    fn run_root_fn(root_limit: u64, body: tasks::layout::Body) -> u8 {
        let mut ctx = context::new(root_limit);
        causes::task_start(&mut ctx).expect("start root causes");
        let mut arg = 0u64;
        let mut out = 0u64;
        // SAFETY: pinned stack context and arg/out slots live for the entire root run.
        unsafe {
            run_root(
                &raw mut ctx,
                body,
                (&raw mut arg).cast(),
                (&raw mut out).cast(),
                8,
                8,
                SchedulerProvider::default(),
            )
        }
    }

    fn cross_plain(bytes: u64) -> Cross {
        Cross {
            bytes,
            owners: ptr::null(),
            count: 0,
            at: 0,
            len: bytes,
        }
    }

    fn value_layout(bytes: usize) -> ValueLayout {
        ValueLayout {
            bytes,
            align: 8,
            logical: bytes as u64,
            clean: None,
        }
    }

    #[test]
    fn cores_split_charge_and_nested_drop_refund() {
        unsafe extern "C" fn body(c: *mut Context, _out: *mut u8, _input: *mut u8) -> u8 {
            // SAFETY: live root task context.
            unsafe {
                let root = root_new(4);
                let before = (*c).available();
                assert_eq!(hirsel_core_cores_available(root), 4);

                // Count refusal: requesting > available returns null with (requested, available).
                let over = hirsel_core_cores_split(c, root, 5);
                assert!(over.cores.is_null());
                assert_eq!(over.requested, 5);
                assert_eq!(over.available, 4);
                assert_eq!((*c).available(), before);

                // Uniform 64-byte charge even for n == 0; 63-byte limit refuses.
                (*c).limit_enter(charge::CORES_HANDLE - 1).unwrap();
                let tight = hirsel_core_cores_split(c, root, 0);
                assert!(tight.cores.is_null());
                assert_eq!(tight.requested, charge::CORES_HANDLE);
                assert_eq!(tight.available, charge::CORES_HANDLE - 1);
                (*c).limit_exit();

                let zero = hirsel_core_cores_split(c, root, 0);
                assert!(!zero.cores.is_null());
                assert_eq!(hirsel_core_cores_available(zero.cores), 0);
                assert_eq!((*c).available(), before - charge::CORES_HANDLE);
                hirsel_core_cores_drop(c, zero.cores);
                assert_eq!((*c).available(), before);

                // Nested splits: drop parent first, then child; remainder forwards to root.
                let mid = hirsel_core_cores_split(c, root, 3);
                assert!(!mid.cores.is_null());
                assert_eq!(hirsel_core_cores_available(root), 1);
                let leaf = hirsel_core_cores_split(c, mid.cores, 2);
                assert!(!leaf.cores.is_null());
                assert_eq!(hirsel_core_cores_available(mid.cores), 1);
                assert_eq!(hirsel_core_cores_available(leaf.cores), 2);
                assert_eq!((*c).available(), before - 2 * charge::CORES_HANDLE);

                hirsel_core_cores_drop(c, mid.cores);
                assert_eq!(hirsel_core_cores_available(root), 2);
                assert_eq!((*c).available(), before - charge::CORES_HANDLE);

                hirsel_core_cores_drop(c, leaf.cores);
                assert_eq!(hirsel_core_cores_available(root), 4);
                assert_eq!((*c).available(), before);

                root_drop(root);
                0
            }
        }
        assert_eq!(run_root_fn(1 << 20, body), 0);
    }

    static POOL_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn spawn_unit_on_admission_order_and_reclaim() {
        let _guard = POOL_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        unsafe extern "C" fn helper_body(_c: *mut Context, out: *mut u8, input: *mut u8) -> u8 {
            assert_eq!(
                crate::units::on_dedicated_slot(),
                crate::units::dedicated_shard_count() != 0,
            );
            // SAFETY: input holds 8-byte code word + 8-byte u64 payload; out holds 8-byte u64.
            unsafe {
                let x = input.add(8).cast::<u64>().read_unaligned();
                out.cast::<u64>().write_unaligned(x + 1);
            }
            0
        }
        unsafe extern "C" fn root_body(c: *mut Context, _out: *mut u8, _input: *mut u8) -> u8 {
            let entry = SpawnEntry {
                bridge: helper_body,
                adapter: 0,
                layout: TaskLayout {
                    input: ValueLayout {
                        bytes: 16,
                        align: 8,
                        logical: 8,
                        clean: None,
                    },
                    result: ValueLayout {
                        bytes: 8,
                        align: 8,
                        logical: 8,
                        clean: None,
                    },
                },
                x: Cross {
                    bytes: 16,
                    owners: ptr::null(),
                    count: 0,
                    at: 8,
                    len: 8,
                },
                r: Cross {
                    bytes: 8,
                    owners: ptr::null(),
                    count: 0,
                    at: 0,
                    len: 8,
                },
            };
            // SAFETY: live root task context; `entry` and stack buffers stay pinned for each call.
            unsafe {
                let root = root_new(2);
                let mut buf = [0u64, 41u64];

                // 1. Core admission fails before bytes when available == 0.
                let empty = hirsel_core_cores_split(c, root, 0);
                assert!(!empty.cores.is_null());
                let refused = hirsel_core_spawn_unit_on(
                    c,
                    0,
                    empty.cores,
                    1 << 40,
                    buf.as_mut_ptr().cast(),
                    &raw const entry,
                    0,
                );
                assert!(refused.task.is_null());
                assert_eq!(refused.requested, 1);
                assert_eq!(refused.available, 0);
                hirsel_core_cores_drop(c, empty.cores);

                // 2. Task-byte refusal leaves cores.available untouched.
                let byte_refused = hirsel_core_spawn_unit_on(
                    c,
                    0,
                    root,
                    1 << 40,
                    buf.as_mut_ptr().cast(),
                    &raw const entry,
                    0,
                );
                assert!(byte_refused.task.is_null());
                assert_eq!(hirsel_core_cores_available(root), 2);

                // 3. Spawn 2 helpers, verify 3rd refuses, join 1st, abandon 2nd.
                let s1 = hirsel_core_spawn_unit_on(
                    c,
                    0,
                    root,
                    4096,
                    buf.as_mut_ptr().cast(),
                    &raw const entry,
                    0,
                );
                assert!(!s1.task.is_null());
                let mut buf2 = [0u64, 99u64];
                let s2 = hirsel_core_spawn_unit_on(
                    c,
                    0,
                    root,
                    4096,
                    buf2.as_mut_ptr().cast(),
                    &raw const entry,
                    0,
                );
                assert!(!s2.task.is_null());
                assert_eq!(hirsel_core_cores_available(root), 0);

                let s3 = hirsel_core_spawn_unit_on(
                    c,
                    0,
                    root,
                    4096,
                    buf.as_mut_ptr().cast(),
                    &raw const entry,
                    0,
                );
                assert!(s3.task.is_null());
                assert_eq!((s3.requested, s3.available), (1, 0));

                let mut res1 = 0u64;
                let j1 = hirsel_core_join(c, s1.task, (&raw mut res1).cast(), 0);
                assert_eq!(j1.status, 0);
                assert_eq!(j1.kind, 0);
                assert_eq!(res1, 42);
                assert_eq!(hirsel_core_cores_available(root), 1);

                crate::units_lang::abandon(c, s2.task);
                assert_eq!(hirsel_core_cores_available(root), 2);

                // 4. Dropped split with active loan: try_join returns core to live ancestor.
                // Spawn a second helper `s5` and join it so `s4` is displaced out of the
                // worker's private LIFO slot and guaranteed to run without busy-spinning.
                let sub = hirsel_core_cores_split(c, root, 1);
                assert!(!sub.cores.is_null());
                assert_eq!(hirsel_core_cores_available(root), 1);
                let mut buf4 = [0u64, 7u64];
                let s4 = hirsel_core_spawn_unit_on(
                    c,
                    0,
                    sub.cores,
                    4096,
                    buf4.as_mut_ptr().cast(),
                    &raw const entry,
                    0,
                );
                assert!(!s4.task.is_null());
                hirsel_core_cores_drop(c, sub.cores);
                assert_eq!(hirsel_core_cores_available(root), 1);

                let mut buf5 = [0u64, 19u64];
                let s5 = hirsel_core_spawn_unit_on(
                    c,
                    0,
                    root,
                    4096,
                    buf5.as_mut_ptr().cast(),
                    &raw const entry,
                    0,
                );
                assert!(!s5.task.is_null());
                assert_eq!(hirsel_core_cores_available(root), 0);
                let mut res5 = 0u64;
                let j5 = hirsel_core_join(c, s5.task, (&raw mut res5).cast(), 0);
                assert_eq!((j5.status, j5.kind, res5), (0, 0, 20));
                assert_eq!(hirsel_core_cores_available(root), 1);

                let mut res4 = 0u64;
                let mut joined4 = false;
                for _ in 0..5000 {
                    let tj = hirsel_core_try_join(c, s4.task, (&raw mut res4).cast());
                    if tj.kind != 3 {
                        assert_eq!(tj.kind, 0);
                        assert_eq!(res4, 8);
                        joined4 = true;
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
                assert!(joined4, "s4 did not finish within 5s");
                assert_eq!(hirsel_core_cores_available(root), 2);

                root_drop(root);
                let _ = (cross_plain(8), value_layout(8));
                0
            }
        }
        for cores in [0, 2] {
            let status = crate::units::launch_with_dedicated(
                1,
                2,
                crate::units::DedicatedConfig {
                    cores,
                    ..Default::default()
                },
                None,
                0,
                2,
                &|| run_root_fn(1 << 20, root_body),
            );
            assert_eq!(status, 0);
        }
    }
}
