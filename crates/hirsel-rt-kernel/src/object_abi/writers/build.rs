//! Admission and receipt for the outermost streaming callback.
use super::{BOUNDS, Context, SequenceFrame, WriteRoot, bounds};
use crate::region::Region;
use hirsel_core_layout::{
    charge,
    writer::{OVERFLOW, Sequence, check_receipt},
};

/// # Safety
/// The checked call supplies the region slot, a scoped closure with the writer
/// ABI, and disjoint, aligned result storage. Both plans are emitter constants.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_build_stream(
    ctx: *mut Context,
    dest: *mut u8,
    region: *mut *mut Region,
    capacity: u64,
    closure: *const u64,
    callback: u64,
    result: u64,
    id: u64,
    site: u64,
) -> u8 {
    let width = result & 255;
    let tag = unsafe { dest.add(((result >> 8) & 255) as usize) };
    let overflow = || {
        unsafe {
            tag.write(1);
            dest.add(((result >> 24) & 255) as usize).write(0);
        }
        0
    };
    if capacity > u64::MAX >> (64 - 8 * width) {
        return overflow();
    }
    let previous = charge::round8(capacity);
    let bytes = capacity
        .checked_add(16)
        .and_then(|n| usize::try_from(n).ok());
    // The existing builder admission checks the header and the rounding together.
    let too_large = capacity > u64::MAX - 16 - charge::ROUND_MASK || bytes.is_none();
    let allocation = unsafe {
        crate::abi::hirsel_core_region_slot_alloc(
            ctx,
            region,
            bytes.unwrap_or(usize::MAX),
            8,
            if too_large {
                u64::MAX
            } else {
                previous.unwrap()
            },
            too_large,
        )
    };
    let block = allocation.pointer;
    if block.is_null() {
        unsafe { crate::causes::record_capacity(&mut *ctx, allocation.capacity, site) };
        return 1;
    }
    let entry = unsafe { (**region).entry() };
    let header = width * (callback & 255);
    if header > capacity {
        return overflow();
    }
    let data = unsafe { block.add(16) } as u64;
    let mut root = WriteRoot {
        data,
        width,
        capacity,
        used: header,
        active: 0,
        failure: 0,
        build_id: id,
    };
    let mut frame = SequenceFrame {
        root: (&raw mut root) as u64,
        start: 0,
        sequence: Sequence::empty(header),
        finished: 0,
    };
    root.active = (&raw mut frame) as u64;
    if unsafe { (*ctx).execution_ended() } {
        crate::run_stop::leave_on_ended();
    }
    if !unsafe { crate::steps::take_many(ctx, 1, site) } {
        return 1;
    }
    let mut returned = [0u64; 4];
    let place = returned.as_mut_ptr().cast::<u8>();
    let code: super::append::Callback = unsafe { std::mem::transmute(closure.read()) };
    let env = unsafe { closure.add(1).read() } as *mut u8;
    let status = unsafe { code(ctx, place, env, &raw mut frame, region.cast(), site) };
    if status != 0 {
        return status;
    }
    let returned_tag = unsafe { place.add(((callback >> 8) & 255) as usize).read() };
    if root.failure == BOUNDS {
        return unsafe { bounds(ctx, site) };
    }
    if root.failure == OVERFLOW || returned_tag == 1 {
        return overflow();
    }
    let receipt = unsafe {
        place
            .add((callback >> 16) as usize)
            .cast::<[u64; 2]>()
            .read_unaligned()
    };
    if returned_tag != 0
        || root.active != 0
        || check_receipt(frame.finished == 1, id, 0, receipt).is_err()
    {
        return unsafe { bounds(ctx, site) };
    }
    let used = root.used;
    let retained = charge::round8(used).expect("used within admitted capacity");
    unsafe {
        block.cast::<[u64; 2]>().write([used, width]);
        dest.add(((result >> 16) & 255) as usize)
            .cast::<[u64; 8]>()
            .write([
                data,
                used,
                0,
                width,
                block as u64,
                entry as u64,
                previous.unwrap(),
                retained,
            ]);
        tag.write(0);
    }
    0
}
