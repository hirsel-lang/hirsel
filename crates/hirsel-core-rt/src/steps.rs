//! Tests of the kernel module of the same name that run against the whole runtime.
use hirsel_rt_kernel::Joined;
use hirsel_rt_kernel::steps::end;
use hirsel_rt_kernel::steps::grant;
use hirsel_rt_kernel::steps::settle;
use hirsel_rt_kernel::steps::share;
use hirsel_rt_kernel::steps::suspend;

use hirsel_rt_kernel::steps::*;

use hirsel_rt_kernel::context;

#[cfg(feature = "testing")]
use hirsel_rt_kernel::steps::Observation;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixed_fill_turn_exposes_only_the_paid_prefix_to_the_probe() {
        use crate::tasks_tests::{layout, run};
        use hirsel_rt_host::zero::hirsel_core_zero_work;
        use hirsel_rt_kernel::{
            Context,
            tasks::{hirsel_core_join, hirsel_core_spawn},
        };
        unsafe extern "C" fn probe(context: *mut Context, result: *mut u8, input: *mut u8) -> u8 {
            // SAFETY: this test inspects the suspended owner's buffer only while
            // the owner is off the processor. No reference survives this call.
            unsafe {
                let ptr = input.cast::<*const u8>().read();
                assert_eq!(ptr.add(4095).read(), 0);
                assert_eq!(ptr.add(4096).read(), 7);
                assert_eq!(remaining(&*context), Some(2));
                assert!(take_many(context, 1, 44));
                result.cast::<u64>().write(1);
            }
            0
        }
        unsafe extern "C" fn owner(context: *mut Context, result: *mut u8, _: *mut u8) -> u8 {
            // SAFETY: the owner pins the buffer, handle and both bound slots.
            unsafe {
                let mut bytes = [7u8; 8193];
                let address = bytes.as_mut_ptr();
                assert!(take_many(context, SLICE - 1, 31));
                let mut outer = Slot::new();
                let mut inner = Slot::new();
                assert!(hirsel_core_step_enter(context, outer.get(), 13));
                assert!(hirsel_core_step_enter(context, inner.get(), 2));
                assert_eq!(
                    hirsel_core_zero_work(context, std::ptr::null_mut(), address, 8193, 12, 0, 42),
                    1
                );
                let caught = hirsel_core_step_catch(context);
                assert!(caught.caught);
                assert_eq!(caught.site, 42);
                assert_eq!(bytes, [7; 8193]);
                assert_eq!(remaining(&*context), Some(13));
                assert!(hirsel_core_step_enter(context, inner.get(), 5));
                let mut input = address.cast_const();
                let child = hirsel_core_spawn(
                    context,
                    0,
                    0,
                    (&raw mut input).cast(),
                    probe,
                    layout::<*const u8, u64>(8),
                    0,
                );
                assert!(!child.task.is_null());
                assert_eq!(
                    hirsel_core_zero_work(context, std::ptr::null_mut(), address, 8193, 12, 0, 43),
                    0
                );
                assert_eq!(bytes, [0; 8193]);
                assert_eq!(remaining(&*context), Some(1));
                let joined = hirsel_core_join(context, child.task, result, 0);
                assert_eq!((joined.kind, joined.status), (0, 0));
                hirsel_core_step_leave(context);
                assert_eq!(remaining(&*context), Some(9));
                hirsel_core_step_leave(context);
                assert_eq!((*context).steps, SLICE as i64 - 2);
                assert!(take_many(context, SLICE - 2, 45));
            }
            0
        }
        let (seen, events) = run(owner, ());
        assert_eq!(seen, 1);
        assert_eq!(
            events
                .iter()
                .filter(|e| e.kind == hirsel_core_layout::event::STEP_SLICE)
                .count(),
            2
        );
    }

    #[test]
    fn nested_spawn_refunds_only_after_the_last_participant() {
        let mut parent = context::new(4096);
        let mut child = context::new(4096);
        // SAFETY: each charged step runs with exclusive access to its task.
        unsafe {
            let mut outer = hirsel_rt_kernel::steps::Slot::new();
            assert!(hirsel_core_step_enter(&mut parent, outer.get(), 100));
            assert!(take_many(&mut parent, 7, 1));
            let mut inner = hirsel_rt_kernel::steps::Slot::new();
            assert!(hirsel_core_step_enter(&mut parent, inner.get(), 60));
            assert!(take_many(&mut parent, 9, 2));
            let id = parent.step_bounds.last().unwrap().id();
            share(&mut child, &mut parent);
            assert!(hirsel_rt_kernel::steps::is_active(&child, id));
            suspend(&mut parent);
            assert!(take_many(&mut child, 11, 3));
            suspend(&mut child);
            leave(&mut parent);
            assert_eq!(remaining(&parent), Some(33));
            let (donor, half) = grant(&mut child).unwrap();
            assert_eq!(half, 20);
            end(&mut child);
            assert_eq!(remaining(&parent), Some(33));
            settle(donor, half - 3);
            assert_eq!(remaining(&parent), Some(70));
        }
    }

    /// A caught `OutOfTime` names its account by id, so two accounts that are
    /// ever open in one process never share one, whichever tasks opened them and
    /// however many ranges those tasks went through.
    #[test]
    fn accounts_opened_by_concurrent_tasks_have_distinct_ids() {
        let per_task = 2 * hirsel_rt_kernel::steps::ID_RANGE as usize + 3;
        let tasks: Vec<_> = (0..4)
            .map(|_| {
                std::thread::spawn(move || {
                    let mut context = context::new(1 << 16);
                    (0..per_task)
                        .map(|_| {
                            // SAFETY: this thread owns the context.
                            unsafe {
                                let mut bound = hirsel_rt_kernel::steps::Slot::new();
                                assert!(hirsel_core_step_enter(&mut context, bound.get(), 1));
                                let id = context.step_bounds.last().unwrap().id();
                                hirsel_core_step_leave(&mut context);
                                id
                            }
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        let mut ids: Vec<u64> = tasks.into_iter().flat_map(|task| task.joined()).collect();
        assert!(ids.iter().all(|id| *id != 0));
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 4 * per_task);
    }
}

mod work;
