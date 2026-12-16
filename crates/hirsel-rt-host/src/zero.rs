//! `rt.zero_bytes` (hirsel-core-ir crate docs, "Zero fill"): a large zero fill
//! of list storage that leaves never-backed pages of a dedicated mapping alone.
//!
//! A dedicated mapping is private and anonymous, so a page with no page table
//! entry (neither present nor swapped, per the host's page map,
//! the kernel's `host::sys::page_map`) reads as zero and stays zero until something writes
//! it. Only the block's owner writes it, and the owner is in this call. Every
//! other page is written as `memset` would. Without a page map (on Darwin, or
//! when it cannot be opened), or outside a dedicated mapping, the whole span is
//! written.

use std::cell::OnceCell;
use std::fs::File;
use std::os::unix::fs::FileExt;
use std::ptr::NonNull;

use hirsel_rt_kernel::extent::page_bytes;
use hirsel_rt_kernel::task_heap::is_dedicated;

const PRESENT: u64 = 1 << 63;
const SWAPPED: u64 = 1 << 62;
/// Pagemap entries read per `pread`.
const BATCH: usize = 512;

thread_local! {
    // Embedded workers exit at stop. Each worker releases the descriptor it opened.
    static PAGE_MAP: OnceCell<Option<File>> = const { OnceCell::new() };
}

/// Zero `len` bytes at `at`.
///
/// # Safety
/// `at..at + len` is writable and inside the live storage block whose payload
/// starts at `block`, and the caller owns that block.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_zero_bytes(block: *mut u8, at: *mut u8, len: u64) {
    let len = len as usize;
    if len == 0 {
        return;
    }
    let page = page_bytes();
    let start = at.addr();
    let end = start + len;
    let first = start.next_multiple_of(page);
    let last = end & !(page - 1);
    if first >= last || !NonNull::new(block).is_some_and(is_dedicated) {
        // SAFETY: the caller's span is writable.
        unsafe { at.write_bytes(0, len) };
        return;
    }
    PAGE_MAP.with(|slot| {
        let Some(file) = slot.get_or_init(hirsel_rt_kernel::host::sys::page_map) else {
            // SAFETY: the caller's span is writable.
            unsafe { at.write_bytes(0, len) };
            return;
        };
        // Only a confirmed hole ends a run. Partial pages and unread
        // batches stay in the run, including across page-map reads.
        let mut run = start;
        let mut entries = [0u64; BATCH];
        let mut next = first;
        while next < last {
            let count = ((last - next) / page).min(BATCH);
            let bytes = count * 8;
            let buffer = unsafe {
                // SAFETY: `entries` is `BATCH` initialized words, viewed as bytes.
                std::slice::from_raw_parts_mut(entries.as_mut_ptr().cast::<u8>(), bytes)
            };
            let offset = (next / page * 8) as u64;
            if file.read_exact_at(buffer, offset).is_ok() {
                for (i, &entry) in entries[..count].iter().enumerate() {
                    if entry & (PRESENT | SWAPPED) == 0 {
                        let hole = next + i * page;
                        if run < hole {
                            // SAFETY: the run ends before this whole absent page.
                            unsafe { at.add(run - start).write_bytes(0, hole - run) };
                        }
                        run = hole + page;
                    }
                }
            }
            next += count * page;
        }
        if run < end {
            // SAFETY: the final run lies entirely inside the caller's span.
            unsafe { at.add(run - start).write_bytes(0, end - run) };
        }
    });
}

/// # Safety
/// As for [`hirsel_core_zero_bytes`]. The task owns the uncommitted span
/// across each turn and the context is flushed at the work charge.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_zero_work(
    context: *mut hirsel_rt_kernel::Context,
    block: *mut u8,
    at: *mut u8,
    units: u64,
    shift: u64,
    weight: u64,
    site: u64,
) -> u8 {
    let work = hirsel_core_ids::work_steps::Work::from_operands(shift, weight);
    // SAFETY: the page-map borrow ends before the next checkpoint.
    u8::from(!unsafe {
        hirsel_rt_kernel::steps::run_work(context, work, units, site, |part| {
            hirsel_core_zero_bytes(block, at.add(part.start as usize), part.end - part.start);
        })
    })
}
