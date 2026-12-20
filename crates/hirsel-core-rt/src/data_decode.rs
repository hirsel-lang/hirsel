//! FORM data_decode. A task owns its uncommitted decode image across step
//! checkpoints and task-heap allocations, either of which can abandon a fiber.
use hirsel_data::Limits;
use hirsel_rt_kernel::data_decode::Pending;
use hirsel_rt_kernel::{Context, block, causes};
use std::{mem::ManuallyDrop, ptr::NonNull};

pub(crate) mod boundary;
#[cfg(test)]
mod boundary_tests;
#[cfg(test)]
mod entry_stop_tests;
pub(crate) mod native;
pub(crate) mod witness;

use boundary::{Refused, Settled};
use witness::Witness;

fn journal(cx: &mut Context) -> &mut Option<ManuallyDrop<Pending>> {
    // SAFETY: the decoder installs the journal before allocation, records each
    // unpublished block once and takes it only on refusal or publication.
    unsafe { cx.decode_journal() }
}

/// Each `reclaim`: its thread, the plan blocks it received, and the payer's
/// available bytes after its refund.
#[cfg(test)]
static RECLAIMED: std::sync::Mutex<Vec<(std::thread::ThreadId, usize, u64)>> =
    std::sync::Mutex::new(Vec::new());

fn reclaim(pending: Pending, cx: &Context) {
    #[cfg(test)]
    let blocks = pending.image.blocks.len();
    for b in pending.image.blocks.into_iter().skip(1) {
        if let Some(p) = NonNull::new(b.address as *mut u8) {
            // SAFETY: the block has never been published. Its children
            // are separate entries in the same allocation journal.
            unsafe {
                block::free_in(cx, p, b.charge);
            }
        }
    }
    if pending.scratch != 0 {
        unsafe { cx.current.payer() }.refund(pending.scratch);
    }
    #[cfg(test)]
    RECLAIMED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push((std::thread::current().id(), blocks, cx.available()));
}

unsafe fn borrowed<'a>(header: *const hirsel_rt_kernel::provider::Buffer) -> &'a [u8] {
    // SAFETY: FORM lends an initialized, pinned sequence header and its range.
    unsafe {
        if (*header).len == 0 {
            &[]
        } else {
            std::slice::from_raw_parts((*header).data, (*header).len)
        }
    }
}

unsafe extern "C" {
    /// # Safety
    /// FORM supplies live borrowed envelope and Bytes headers, the writable result
    /// slot the envelope describes, and the exclusively running context.
    pub(crate) fn hirsel_core_data_decode(
        cx: *mut std::ffi::c_void,
        witness: *const hirsel_rt_kernel::provider::Buffer,
        bytes: *const hirsel_rt_kernel::provider::Buffer,
        input: u64,
        depth: u64,
        nodes: u64,
        collection: u64,
        decoded: u64,
        comparison: u64,
        diagnostics: u64,
        validation_steps: u64,
        validation_bytes: u64,
        output: *mut u8,
        site: u64,
    ) -> u8;
}

#[cfg(target_vendor = "apple")]
core::arch::global_asm!(".private_extern ___hirsel_decode_bound");
#[cfg(not(target_vendor = "apple"))]
core::arch::global_asm!(".hidden __hirsel_decode_bound");

// Only the independent FORM member supplies the statically linked entry.
#[unsafe(export_name = "__hirsel_decode_bound")]
unsafe extern "C" fn decode_bound(
    cx: *mut Context,
    witness: *const hirsel_rt_kernel::provider::Buffer,
    bytes: *const hirsel_rt_kernel::provider::Buffer,
    limits: &[u64; 9],
    output: *mut u8,
    site: u64,
    entry: native::Entry,
) -> u8 {
    let limits = Limits::from(*limits);
    // SAFETY: both headers and their buffers remain borrowed across any slice
    // boundary.
    let (envelope, bytes) = unsafe { (borrowed(witness), borrowed(bytes)) };
    let witness = Witness::open(envelope).unwrap_or_else(|_| mismatched());
    let mut component = native::Native {
        digest: native::COMPONENT,
        entry,
    };
    // SAFETY: as this entry's own contract.
    let settled =
        unsafe { boundary::decode(cx, &mut component, witness, bytes, limits, output, site) };
    status(unsafe { &mut *cx }, settled, site)
}

/// The FORM status of a settled decode.
fn status(cx: &mut Context, settled: Settled, site: u64) -> u8 {
    match settled {
        Settled::Committed => 0,
        Settled::Stopped => 1,
        Settled::Refused(refused) => refusal(cx, refused, site),
        Settled::Witness(_) | Settled::Plan(_) => mismatched(),
        Settled::Fault => faulted(),
    }
}

/// A witness or plan the linked component cannot run, which no program built
/// from source carries: the run stops before anything is published.
#[cold]
fn mismatched() -> ! {
    hirsel_rt_kernel::run_stop::stop_static(b"DataWitness")
}

/// The linked component broke its contract: a fault in loaded code. Nothing
/// was published and every admitted byte has returned.
#[cold]
fn faulted() -> ! {
    hirsel_rt_kernel::run_stop::stop_static(b"Code")
}

fn refusal(cx: &mut Context, refused: Refused, site: u64) -> u8 {
    match refused {
        Refused::HostMemory => hirsel_rt_kernel::run_stop::stop_static(b"HostMemory"),
        Refused::Stack => hirsel_rt_kernel::run_stop::stop_static(b"Stack"),
        Refused::Capacity {
            requested,
            available,
        } => {
            // SAFETY: the allocating FORM call owns its prepaid failure cell.
            unsafe {
                causes::record_capacity(
                    cx,
                    hirsel_rt_kernel::limit::Capacity {
                        requested,
                        available,
                    },
                    site,
                );
            }
            1
        }
    }
}
