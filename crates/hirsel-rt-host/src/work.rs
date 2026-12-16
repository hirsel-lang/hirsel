//! Task-stack work over borrowed inputs and private, unpublished storage.

use hirsel_core_ids::work_steps::table;
use hirsel_rt_kernel::{Context, abi::hirsel_core_compare_bytes, steps::run_work};

mod hash;
pub use hash::*;

/// # Safety
/// The running task owns the flushed context and both spans of `bytes` bytes.
/// Only the destination may change. The spans may overlap.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_copy_work(
    context: *mut Context,
    dst: *mut u8,
    src: *const u8,
    bytes: u64,
    site: u64,
) -> u8 {
    // SAFETY: copying from the far end of a right shift preserves unread input.
    unsafe {
        u8::from(!run_work(context, table::COPY, bytes, site, |part| {
            let at = if dst.addr() > src.addr() && dst.addr() - src.addr() < bytes as usize {
                bytes - part.end
            } else {
                part.start
            } as usize;
            std::ptr::copy(src.add(at), dst.add(at), (part.end - part.start) as usize);
        }))
    }
}

/// # Safety
/// The running task owns the flushed context and private destination of
/// `width * count` bytes. The immutable pattern of `width` bytes is disjoint.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_fill_work(
    context: *mut Context,
    dst: *mut u8,
    pattern: *const u8,
    width: u64,
    count: u64,
    site: u64,
) -> u8 {
    // SAFETY: the first period can straddle the pattern's end. Duplicate only
    // complete initialized bytes within this chunk, including a partial tail.
    unsafe {
        u8::from(!run_work(
            context,
            table::COPY,
            width * count,
            site,
            |part| {
                let out = dst.add(part.start as usize);
                let len = (part.end - part.start) as usize;
                if width == 1 {
                    out.write_bytes(pattern.read(), len);
                    return;
                }
                let offset = (part.start % width) as usize;
                let mut written = len.min(width as usize);
                let head = written.min(width as usize - offset);
                out.copy_from_nonoverlapping(pattern.add(offset), head);
                if written > head {
                    out.add(head)
                        .copy_from_nonoverlapping(pattern, written - head);
                }
                while written < len {
                    let more = written.min(len - written);
                    out.add(written).copy_from_nonoverlapping(out, more);
                    written += more;
                }
            },
        ))
    }
}

/// # Safety
/// The running task owns the flushed context and private signed result byte.
/// Both input spans are immutable and may be null only when empty.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_compare_work(
    context: *mut Context,
    a: *const u8,
    a_len: u64,
    b: *const u8,
    b_len: u64,
    out: *mut i8,
    site: u64,
) -> u8 {
    let units = a_len + b_len;
    let common = a_len.min(b_len);
    let mut order = 0;
    // SAFETY: both lengths fit isize. Each compared byte pair consumes two
    // logical units. An unequal prefix still owes the whole row.
    unsafe {
        if !run_work(context, table::COPY, units, site, |part| {
            if part.start == 0 && part.end == units {
                order = hirsel_core_compare_bytes(a, a_len, b, b_len);
                return;
            }
            let start = part.start / 2;
            let end = common.min(part.end / 2);
            if order == 0 && start < end {
                let len = end - start;
                order = hirsel_core_compare_bytes(
                    a.add(start as usize),
                    len,
                    b.add(start as usize),
                    len,
                );
            }
        }) {
            return 1;
        }
        out.write(if order == 0 {
            a_len.cmp(&b_len) as i8
        } else {
            order
        });
    }
    0
}
