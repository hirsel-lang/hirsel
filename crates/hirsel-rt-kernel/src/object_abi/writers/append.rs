//! Invoke a scoped sequence child and publish it on successful receipt.
use super::*;
use hirsel_core_layout::writer::{OVERFLOW, ReceiptError};
use std::mem::MaybeUninit;

pub(super) type Callback =
    unsafe extern "C" fn(*mut Context, *mut u8, *mut u8, *mut SequenceFrame, *mut u8, u64) -> u8;

/// # Safety
/// The checked closure has the public destination-passing callback ABI. Its
/// code and environment remain live while this call owns the child. The plan
/// is compiled from its result recipe. No mutable Rust borrow crosses the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_writer_append(
    ctx: *mut Context,
    parent: *mut SequenceFrame,
    region: *mut u8,
    closure: *const u64,
    fit: *mut u8,
    plan: u64,
    site: u64,
) -> u8 {
    let root = unsafe { (*parent).root } as *mut WriteRoot;
    let mut slot = MaybeUninit::<SequenceFrame>::uninit();
    let child = slot.as_mut_ptr();
    let opened =
        unsafe { (*parent).begin_append(parent as u64, child as u64, &mut *root, plan & 255) };
    let failed = |error| match error {
        ReceiptError::Bounds => unsafe { bounds(ctx, site) },
        ReceiptError::Overflow => {
            unsafe { fit.write(0) };
            0
        }
    };
    match opened {
        Ok(frame) => unsafe { child.write(frame) },
        Err(error) => return failed(error),
    }
    let poison = || unsafe {
        if (*root).failure == 0 {
            (*root).failure = BOUNDS;
        }
        (*root).active = 0;
    };
    if unsafe { (*ctx).execution_ended() } {
        crate::run_stop::leave_on_ended();
    }
    if !unsafe { crate::steps::take_many(ctx, 1, site) } {
        poison();
        return 1;
    }
    let code: Callback = unsafe { std::mem::transmute(closure.read()) };
    let env = unsafe { closure.add(1).read() } as *mut u8;
    let mut result = [0u64; 4];
    let dest = result.as_mut_ptr().cast::<u8>();
    let status = unsafe { code(ctx, dest, env, child, region, site) };
    if status != 0 {
        poison();
        return status;
    }
    let tag = unsafe { dest.add(((plan >> 8) & 255) as usize).read() };
    if tag == 1 {
        unsafe {
            if (*root).failure == BOUNDS {
                return bounds(ctx, site);
            }
            (*root).failure = OVERFLOW;
            (*root).active = 0;
            fit.write(0);
        }
        return 0;
    }
    if tag != 0 {
        poison();
        return unsafe { bounds(ctx, site) };
    }
    let words = unsafe { dest.add((plan >> 16) as usize).cast::<u64>().cast_const() };
    let receipt = unsafe { [words.read_unaligned(), words.add(1).read_unaligned()] };
    match unsafe { (*parent).receive_append(parent as u64, &*child, &mut *root, receipt) } {
        Ok(()) => {
            unsafe { fit.write(1) };
            0
        }
        Err(error) => failed(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hirsel_core_layout::{Scalar, writer::Sequence};

    unsafe extern "C" fn number(
        ctx: *mut Context,
        result: *mut u8,
        env: *mut u8,
        child: *mut SequenceFrame,
        _: *mut u8,
        site: u64,
    ) -> u8 {
        let start = unsafe { (*child).start };
        let build_id = unsafe { (*((*child).root as *const WriteRoot)).build_id };
        let (mut id, mut offset) = (build_id, start);
        let mode = unsafe { env.read() };
        if mode == 2 {
            return 1;
        }
        if mode != 1 {
            let mut fit = 0;
            let source = 42u8;
            let status = unsafe {
                super::super::hirsel_core_writer_emit_leaf(
                    ctx,
                    child,
                    &source,
                    &mut fit,
                    &mut id,
                    &mut offset,
                    Scalar::U8.writer_leaf_code(),
                    site,
                )
            };
            assert_eq!(fit, 1);
            if status != 0 {
                return status;
            }
        }
        if mode == 3 {
            offset -= 1;
        }
        unsafe {
            result.write(0);
            result.add(8).cast::<u64>().write_unaligned(id);
            result.add(16).cast::<u64>().write_unaligned(offset);
        }
        0
    }

    #[test]
    fn only_a_finished_child_commits_and_a_failed_append_cannot_resume() {
        for failed in [1u8, 2, 3] {
            let mut data = [0xaau8; 12];
            let mut root = WriteRoot {
                data: data.as_mut_ptr() as u64,
                width: 2,
                capacity: 12,
                used: 4,
                active: 0,
                failure: 0,
                build_id: 93,
            };
            let mut parent = SequenceFrame {
                root: (&raw mut root) as u64,
                start: 0,
                sequence: Sequence::empty(4),
                finished: 0,
            };
            root.active = (&raw mut parent) as u64;
            let mut fit = 0;
            let mut call = |mode: u8, parent: &mut SequenceFrame| {
                // Each attempted entry has its own prepaid failure cell.
                let mut ctx = crate::context::new(65536);
                crate::causes::task_start(&mut ctx).unwrap();
                let closure = [number as *const () as u64, (&raw const mode) as u64];
                // The callback reads only its captured byte. Its native result is
                // the one-byte tag followed by two aligned receipt words.
                unsafe {
                    hirsel_core_writer_append(
                        &mut ctx,
                        parent,
                        std::ptr::null_mut(),
                        closure.as_ptr(),
                        &mut fit,
                        8 << 16,
                        0,
                    )
                }
            };
            assert_eq!(call(0, &mut parent), 0);
            assert_eq!(parent.sequence.last(), Some((4, 5)));
            assert_eq!(call(failed, &mut parent), 1);
            assert_eq!(parent.sequence.count, 1);
            assert_eq!(parent.sequence.last(), Some((4, 5)));
            assert_eq!(data[4], 42);
            assert_eq!(call(0, &mut parent), 1);
            assert_eq!(root.failure, BOUNDS);
        }
    }
}
