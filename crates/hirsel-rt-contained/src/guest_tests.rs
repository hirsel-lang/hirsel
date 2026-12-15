use super::*;
use crate::guest::*;
use hirsel_rt_kernel::{block, cause, provider::Buffer};
use std::ffi::c_void;

const SITE: u64 = 119;
type Probe<'a> = &'a mut dyn FnMut(*mut c_void) -> u8;

unsafe extern "C" fn step(
    _: *mut Context,
    state: *mut c_void,
    token: *mut c_void,
    _: *mut u64,
    out: *mut u64,
    _: u64,
) -> u8 {
    // SAFETY: push pins the probe and the wrapper owns the reply.
    unsafe {
        let status = (*state.cast::<Probe<'_>>())(token);
        if status == 0 {
            out.write(17);
        }
        status
    }
}

unsafe fn push(ctx: *mut Context, call: &Call, mut probe: Probe<'_>) -> (u8, u64) {
    let mut loan = [3u8; 4];
    let mut args = [[0, 0], [loan.as_mut_ptr() as u64, 4]];
    let mut out = u64::MAX;
    let status = unsafe {
        hirsel_core_contained_call_v4(
            ctx,
            call,
            (&raw mut probe).cast(),
            ptr::null(),
            args.as_mut_ptr(),
            &mut out,
            73,
        )
    };
    assert_eq!(loan, if status == 0 { [0xaa, 3, 3, 3] } else { [3; 4] });
    assert!(!unsafe { (*ctx).contained_active });
    (status, out)
}

fn buffer(bytes: &mut [u8]) -> Buffer {
    Buffer {
        data: bytes.as_mut_ptr(),
        len: bytes.len(),
        capacity: bytes.len(),
    }
}

#[test]
fn copies_and_unaligned_words_pay_exact_work_and_only_owned_reads_allocate() {
    let (_, call) = guest_with_step(HOST_STATE_GUEST, step);
    with_run(|ctx, _, _| unsafe {
        let mut bound = steps::Slot::new();
        assert!(steps::hirsel_core_step_enter(ctx, bound.get(), 128));
        let result = push(ctx, &call, &mut |token| {
            let left = || steps::remaining(&*ctx).unwrap();
            let start = left();
            let available = (*ctx).available();
            let mut size = 0;
            assert_eq!(hirsel_core_guest_size(ctx, token, &mut size, SITE), 0);
            assert_eq!(size, 65536);
            assert_eq!(left(), start);
            assert_eq!(hirsel_core_store_u32(ctx, token, 3, 0xfedcba98, SITE), 0);
            assert_eq!(
                hirsel_core_store_u64(ctx, token, 7, 0x8877665544332211, SITE),
                0
            );
            let mut dst = [0; 12];
            assert_eq!(
                hirsel_core_guest_read_into(ctx, token, 3, &mut buffer(&mut dst), SITE),
                0
            );
            assert_eq!(
                dst,
                [
                    0x98, 0xba, 0xdc, 0xfe, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88
                ]
            );
            dst.reverse();
            assert_eq!(
                hirsel_core_guest_write(ctx, token, 3, &buffer(&mut dst), SITE),
                0
            );
            let mut lo = 0;
            let mut hi = 0;
            assert_eq!(hirsel_core_load_u32(ctx, token, 3, &mut lo, SITE), 0);
            assert_eq!(hirsel_core_load_u64(ctx, token, 7, &mut hi, SITE), 0);
            assert_eq!((lo, hi), (0x55667788, 0x98badcfe11223344));
            assert_eq!(start - left(), 6);
            assert_eq!((*ctx).available(), available);
            for (len, cost, charge) in [
                (0, 0, 0),
                (1, 1, 8),
                (1039, 1, 1040),
                (16384, 1, 16384),
                (16385, 2, 16392),
            ] {
                let at = 65536 - len;
                let mut src: Vec<_> = (0..len).map(|i| (i * 13 + 19) as u8).collect();
                let mut dst = vec![0; len as usize];
                let before = left();
                assert_eq!(
                    hirsel_core_guest_write(ctx, token, at, &buffer(&mut src), SITE),
                    0
                );
                assert_eq!(before - left(), cost);
                assert_eq!(
                    hirsel_core_guest_read_into(ctx, token, at, &mut buffer(&mut dst), SITE),
                    0
                );
                assert_eq!(before - left(), cost * 2);
                assert_eq!(dst, src);
                assert_eq!((*ctx).available(), available);
                let mut owned = buffer(&mut []);
                assert_eq!(
                    hirsel_core_guest_read(ctx, token, at, len, &mut owned, SITE),
                    0
                );
                assert_eq!(before - left(), cost * 3);
                assert_eq!(available - (*ctx).available(), charge);
                assert_eq!((owned.len, owned.capacity), (src.len(), src.len()));
                if len == 0 {
                    assert!(owned.data.is_null());
                } else {
                    assert_eq!(hirsel_core_store_u32(ctx, token, at.min(65532), 0, SITE), 0);
                    assert_eq!(std::slice::from_raw_parts(owned.data, owned.len), src);
                    block::free_in(&*ctx, ptr::NonNull::new(owned.data).unwrap(), charge);
                }
                assert_eq!((*ctx).available(), available);
            }
            0
        });
        assert_eq!(result, (0, 17));
        steps::leave(&mut *ctx);
    });
}

#[test]
fn invalid_ranges_stop_before_copy_or_allocation_and_the_next_instance_is_fresh() {
    let (_, call) = guest_with_step(HOST_STATE_GUEST, step);
    with_run(|ctx, _, _| unsafe {
        let mut bound = steps::Slot::new();
        assert!(steps::hirsel_core_step_enter(ctx, bound.get(), 512));
        let available = (*ctx).available();
        for case in 0..10 {
            let result = push(ctx, &call, &mut |token| {
                let mut value = u64::MAX;
                assert_eq!(hirsel_core_load_u64(ctx, token, 9, &mut value, SITE), 0);
                assert_eq!(value, 0);
                assert_eq!(hirsel_core_store_u64(ctx, token, 9, 99, SITE), 0);
                let left = steps::remaining(&*ctx);
                (*ctx).limit_enter(0).unwrap();
                let mut bytes = [23; 8];
                let mut carrier = buffer(&mut bytes);
                let mut word = u32::MAX;
                let status = match case {
                    0 => hirsel_core_guest_read(ctx, token, u32::MAX, u32::MAX, &mut carrier, SITE),
                    1 => hirsel_core_guest_read(ctx, token, 65537, 0, &mut carrier, SITE),
                    2 => hirsel_core_guest_read_into(ctx, token, 65529, &mut carrier, SITE),
                    3 => hirsel_core_guest_write(ctx, token, 65529, &carrier, SITE),
                    4 => hirsel_core_load_u32(ctx, token, u32::MAX, &mut word, SITE),
                    5 => hirsel_core_load_u64(ctx, token, 65529, &mut value, SITE),
                    6 => hirsel_core_store_u32(ctx, token, 65533, 33, SITE),
                    7 => hirsel_core_store_u64(ctx, token, u32::MAX - 1, 44, SITE),
                    8 => hirsel_core_guest_read(ctx, token, 65536, 1, &mut carrier, SITE),
                    _ => {
                        carrier.len = usize::MAX;
                        hirsel_core_guest_write(ctx, token, 0, &carrier, SITE)
                    }
                };
                (*ctx).limit_exit();
                assert_eq!(status, 1);
                assert_eq!(steps::remaining(&*ctx), left);
                assert_eq!(bytes, [23; 8]);
                assert_eq!(carrier.data, bytes.as_mut_ptr());
                assert_eq!((word, value), (u32::MAX, 0));
                status
            });
            assert_eq!(result, (2, 1));
            assert!((*ctx).causes.is_empty());
            assert_eq!((*ctx).available(), available);
        }
        assert_eq!(
            push(ctx, &call, &mut |token| {
                let mut value = 99;
                let status = hirsel_core_load_u64(ctx, token, 9, &mut value, SITE);
                assert_eq!(value, 0);
                status
            }),
            (0, 17)
        );
        steps::leave(&mut *ctx);
    });
}

#[test]
fn short_work_budget_never_writes_and_capacity_refusal_preserves_the_result() {
    let (_, call) = guest_with_step(HOST_STATE_GUEST, step);
    with_run(|ctx, _, _| unsafe {
        let available = (*ctx).available();
        let mut bound = steps::Slot::new();
        assert!(steps::hirsel_core_step_enter(ctx, bound.get(), 32));
        let mut dst = vec![0x57; 16385];
        let result = push(ctx, &call, &mut |token| {
            let left = steps::remaining(&*ctx).unwrap();
            assert!(steps::take_many(ctx, left - 1, SITE));
            hirsel_core_guest_read_into(ctx, token, 0, &mut buffer(&mut dst), SITE)
        });
        assert_eq!(result, (1, u64::MAX));
        assert!(dst.iter().all(|&b| b == 0x57));
        assert_eq!(steps::remaining(&*ctx), Some(0));
        let caught = steps::hirsel_core_step_catch(ctx);
        assert!(caught.caught);
        assert_eq!(caught.site, SITE);
        assert_eq!((*ctx).available(), available);
        let mut sentinel = [9; 3];
        let mut out = buffer(&mut sentinel);
        let result = push(ctx, &call, &mut |token| {
            (*ctx).limit_enter(15).unwrap();
            let status = hirsel_core_guest_read(ctx, token, 0, 9, &mut out, SITE);
            assert_eq!((*ctx).available(), 15);
            (*ctx).limit_exit();
            status
        });
        assert_eq!(result, (1, u64::MAX));
        assert_eq!((out.data, out.len), (sentinel.as_mut_ptr(), 3));
        let cell = (*ctx).causes.take_first().unwrap();
        let refused = cell.cause();
        assert_eq!((refused.kind(), refused.site), (cause::CAPACITY, SITE));
        assert_eq!((refused.message.data.addr(), refused.message.len), (16, 15));
        (*ctx).primary = Some(cell);
        assert_eq!((*ctx).available(), available);
    });
}

#[test]
fn revoked_prior_invocation_and_wrong_owner_tokens_are_refused_at_the_intrinsic() {
    let (_, call) = guest_with_step(HOST_STATE_GUEST, step);
    with_run(|ctx, _, _| unsafe {
        let mut old = ptr::null_mut();
        let mut size = 0;
        assert_eq!(
            push(ctx, &call, &mut |token| {
                old = token;
                hirsel_core_guest_size(ctx, token, &mut size, SITE)
            }),
            (0, 17)
        );
        assert_eq!(size, 65536);
        size = 37;
        assert_eq!(hirsel_core_guest_size(ctx, old, &mut size, SITE), 1);
        assert_eq!(cause(ctx), b"invalid contained guest memory");
        let mut other = hirsel_rt_kernel::context::new(1024);
        for wrong_owner in [false, true] {
            let result = push(ctx, &call, &mut |token| {
                assert_ne!(token, old);
                let (owner, key) = if wrong_owner {
                    (&raw mut other, token)
                } else {
                    (ctx, old)
                };
                hirsel_core_guest_size(owner, key, &mut size, SITE)
            });
            assert_eq!(result, (1, u64::MAX));
            assert_eq!(size, 37);
            assert_eq!((*ctx).causes.iter().next().unwrap().site, SITE);
            assert_eq!(cause(ctx), b"invalid contained guest memory");
            assert!(other.causes.is_empty());
        }
    });
}

#[test]
fn token_from_discarded_instance_cannot_write_into_its_replacement() {
    let (module, call) = guest_with_step(HOST_STATE_GUEST, step);
    with_run(|ctx, _, _| unsafe {
        let mut old = ptr::null_mut();
        assert_eq!(
            push(ctx, &call, &mut |token| {
                old = token;
                hirsel_core_store_u32(ctx, token, 65533, 99, SITE)
            }),
            (2, 1)
        );
        assert!(Instances::of(&mut *ctx, module).live.is_empty());
        let mut dst = [73; 8];
        let result = push(ctx, &call, &mut |token| {
            assert_ne!(token, old);
            let mut size = 0;
            assert_eq!(hirsel_core_guest_size(ctx, token, &mut size, SITE), 0);
            assert_eq!(size, 65536);
            hirsel_core_guest_read_into(ctx, old, 0, &mut buffer(&mut dst), SITE)
        });
        assert_eq!(result, (1, u64::MAX));
        assert_eq!(dst, [73; 8]);
        assert_eq!(cause(ctx), b"invalid contained guest memory");
    });
}

#[test]
fn token_from_another_task_and_instance_cannot_read_the_parked_guest() {
    let (_, first) = guest_with_step(HOST_STATE_GUEST, step);
    let (_, second) = guest_with_step(HOST_STATE_GUEST, step);
    let mut old = ptr::null_mut();
    with_run(|ctx, _, _| unsafe {
        assert_eq!(
            push(ctx, &first, &mut |token| {
                old = token;
                hirsel_core_store_u64(ctx, token, 3, 92, SITE)
            }),
            (0, 17)
        );
    });
    with_run(|ctx, _, _| unsafe {
        let mut word = 41;
        assert_eq!(
            push(ctx, &second, &mut |token| {
                assert_eq!(hirsel_core_store_u64(ctx, token, 3, 15, SITE), 0);
                hirsel_core_load_u64(ctx, old, 3, &mut word, SITE)
            }),
            (1, u64::MAX)
        );
        assert_eq!(word, 41);
        assert_eq!(cause(ctx), b"invalid contained guest memory");
    });
}

#[test]
fn overlapping_reborrow_cannot_reenter_the_parked_memory() {
    let (_, call) = guest_with_step(HOST_STATE_GUEST, step);
    with_run(|ctx, _, _| unsafe {
        let mut value = 41;
        let result = push(ctx, &call, &mut |token| {
            access(ctx, token, 0, 0, SITE, |_, _, _| {
                assert_eq!(hirsel_core_load_u64(ctx, token, 0, &mut value, SITE), 1);
                Ok(())
            })
        });
        assert_eq!(result, (1, u64::MAX));
        assert_eq!(value, 41);
        assert_eq!(cause(ctx), b"invalid contained guest memory");
    });
}

#[test]
fn read_into_charges_two_steps_beyond_call_before_the_first_byte() {
    let (_, call) = guest_with_step(HOST_STATE_GUEST, step);
    with_run(|ctx, _, _| unsafe {
        let mut bound = steps::Slot::new();
        assert!(steps::hirsel_core_step_enter(ctx, bound.get(), 128));
        let mut dst = vec![0x57; 16385];
        for (len, cost) in [(0, 1), (16385, 3)] {
            let result = push(ctx, &call, &mut |token| {
                let left = steps::remaining(&*ctx).unwrap();
                // Model the caller's normal intrinsic entry step.
                assert!(steps::take_many(ctx, 1, SITE));
                let status = hirsel_core_guest_read_into(
                    ctx,
                    token,
                    2048,
                    &mut buffer(&mut dst[..len]),
                    SITE,
                );
                assert_eq!(left - steps::remaining(&*ctx).unwrap(), cost);
                status
            });
            assert_eq!(result, (0, 17));
            assert!(dst.iter().all(|&b| b == if len == 0 { 0x57 } else { 0 }));
        }
        let result = push(ctx, &call, &mut |token| {
            let left = steps::remaining(&*ctx).unwrap();
            assert!(steps::take_many(ctx, left - 2, SITE));
            assert!(steps::take_many(ctx, 1, SITE));
            dst.fill(0x57);
            hirsel_core_guest_read_into(ctx, token, 2048, &mut buffer(&mut dst), SITE)
        });
        assert_eq!(result, (1, u64::MAX));
        assert!(dst.iter().all(|&b| b == 0x57));
        let caught = steps::hirsel_core_step_catch(ctx);
        assert!(caught.caught);
        assert_eq!(caught.site, SITE);
    });
}
