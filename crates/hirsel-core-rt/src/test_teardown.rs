//! Test-only store `Db` teardown hook.
//! Active only in `@test` binaries that register `store@1/store/verify_teardown`.

use hirsel_rt_kernel::Context;
use std::{
    cell::Cell,
    sync::atomic::{AtomicPtr, Ordering},
};

type TeardownFn = unsafe extern "C" fn(*mut Context, *const u8, u64) -> u8;

static TEARDOWN_FN: AtomicPtr<()> = AtomicPtr::new(std::ptr::null_mut());

thread_local! {
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
}

/// Register `store@1/store/verify_teardown` at test-process entry.
#[unsafe(no_mangle)]
pub(crate) extern "C" fn hirsel_core_test_db_teardown_register(f: *const ()) {
    TEARDOWN_FN.store(f.cast_mut(), Ordering::Release);
}

/// Run the registered `store@1/store/verify_teardown(db)` on a live `Db` during
/// `@test` teardown (`close` or `Db` drop). Runs under an isolated root funding
/// scope and step budget so tight `bound bytes` / step-bound laws are neither
/// starved nor perturbed.
///
/// # Safety
/// `context` is the running task's exclusive context and `db` points to a live
/// `store@1/store/Db` value whose fields have not been dropped yet.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn hirsel_core_test_db_teardown(
    context: *mut Context,
    db: *const u8,
    site: u64,
) -> u8 {
    let raw = TEARDOWN_FN.load(Ordering::Acquire);
    if raw.is_null() {
        return 0;
    }
    // SAFETY: caller passes the task's exclusive context.
    let ctx = unsafe { &mut *context };
    if !ctx.causes.is_empty() || ctx.cancel_requested.load(Ordering::Relaxed) {
        return 0;
    }
    if ACTIVE.with(|active| active.replace(true)) {
        return 0;
    }
    struct ActiveGuard;
    impl Drop for ActiveGuard {
        fn drop(&mut self) {
            ACTIVE.with(|active| active.set(false));
        }
    }
    let _active_guard = ActiveGuard;

    // Isolate memory and step budgets from the test's inner `bound bytes` /
    // step bounds while preserving the task's primary cause cell.
    let budget = ctx.root_limit.max(128 * 1024 * 1024);
    let teardown_funding = hirsel_rt_kernel::limit::Scheduler::root(budget);
    let previous_funding = ctx.swap_funding(teardown_funding);
    ctx.current.bind();
    let saved_steps = hirsel_rt_kernel::steps::isolate(ctx);
    ctx.cancel_shield += 1;

    // SAFETY: `TEARDOWN_FN` was registered from `store@1/store/verify_teardown`
    // whose ABI is `fn(*mut Context, *const Db, u64) -> u8`.
    let teardown: TeardownFn = unsafe { std::mem::transmute(raw) };
    let status = unsafe { teardown(context, db, site) };

    ctx.cancel_shield -= 1;
    saved_steps.restore(ctx);
    let used_funding = ctx.swap_funding(previous_funding);
    ctx.current.bind();
    drop(used_funding);
    status
}

#[cfg(test)]
mod tests {
    use super::*;
    use hirsel_rt_kernel::steps::{
        NestedWork, SLICE, Slot, enter_at, hirsel_core_work_open, hirsel_core_work_progress, leave,
        remaining, take_many,
    };

    unsafe extern "C" fn charged_work_teardown(
        context: *mut Context,
        _db: *const u8,
        site: u64,
    ) -> u8 {
        let mut cursor = std::mem::MaybeUninit::<NestedWork>::uninit();
        // SAFETY: `context` is exclusively owned by this test and `cursor` is live.
        unsafe {
            assert_eq!(
                hirsel_core_work_open(context, cursor.as_mut_ptr(), 2048, 0, 16, site),
                0
            );
            let mut cursor = cursor.assume_init();
            assert_eq!(
                hirsel_core_work_progress(context, &raw mut cursor, 2048, 1),
                0
            );
        }
        0
    }

    #[test]
    fn repeated_teardown_with_charged_work_does_not_overflow_step_slice_tail() {
        let previous = TEARDOWN_FN.swap(
            charged_work_teardown as *const () as *mut (),
            Ordering::AcqRel,
        );
        struct Restore(Option<*mut ()>);
        impl Drop for Restore {
            fn drop(&mut self) {
                if let Some(prev) = self.0.take() {
                    TEARDOWN_FN.store(prev, Ordering::Release);
                }
            }
        }
        let _restore = Restore(Some(previous));

        let mut ctx = hirsel_rt_kernel::context::new(1 << 20);
        hirsel_rt_kernel::causes::task_start(&mut ctx).unwrap();
        let mut slot = Slot::new();
        // SAFETY: `ctx` is exclusively owned and `slot` outlives the scope.
        unsafe {
            assert!(enter_at(&mut ctx, slot.get(), 120, 1));
            assert!(take_many(&mut ctx, 20, 2));
            let steps_before = ctx.steps;
            let tail_before = ctx.step_slice_tail;
            assert_eq!(remaining(&ctx), Some(100));

            for site in 10..18 {
                assert_eq!(
                    hirsel_core_test_db_teardown(&raw mut ctx, std::ptr::null(), site),
                    0
                );
                assert_eq!(ctx.steps, steps_before);
                assert_eq!(ctx.step_slice_tail, tail_before);
                assert_eq!(remaining(&ctx), Some(100));
            }

            leave(&mut ctx);
            assert_eq!(ctx.steps as u64 + ctx.step_slice_tail, SLICE - 20);
        }
    }
}
