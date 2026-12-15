use super::{Call, Context, Live, Stop, round8, steps, v4};
use hirsel_rt_kernel::{block, provider::Buffer};
use std::ptr::{self, NonNull};

pub(super) const BYTES: u8 = 6;

#[repr(C)]
pub(super) struct ByteCall {
    pub call: Call,
    pub cap: u32,
    pub offset: u8,
    pub length: u8,
    pub reserved: [u8; 2],
}

const _: () = {
    assert!(size_of::<ByteCall>() == 72);
    assert!(std::mem::offset_of!(ByteCall, cap) == 64);
    assert!(size_of::<Buffer>() == 24);
};

pub(super) struct Staged {
    ctx: *mut Context,
    buffer: Option<Buffer>,
}

impl Drop for Staged {
    fn drop(&mut self) {
        if let Some(buffer) = self.buffer.take()
            && let Some(data) = NonNull::new(buffer.data)
        {
            // SAFETY: the owner has not transferred the block to the caller.
            unsafe { block::free_in(&*self.ctx, data, round8(buffer.len as u64)) }
        }
    }
}

impl Staged {
    /// # Safety
    /// The caller reserves a full Buffer for BYTES, one word otherwise.
    pub unsafe fn publish(mut self, dst: *mut u64, bits: u64) {
        unsafe {
            match self.buffer.take() {
                Some(buffer) => dst.cast::<Buffer>().write(buffer),
                None => dst.write(bits),
            }
        }
    }
}

#[cfg(test)]
thread_local! {
    pub(super) static CANCEL_STAGED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// # Safety
/// Only the owning task may stage an idle instance's result. The static
/// descriptor includes the ByteCall suffix exactly for the BYTES tag.
pub(super) unsafe fn stage(
    ctx: *mut Context,
    descriptor: *const Call,
    live: &Live,
    bits: u64,
    site: u64,
) -> Result<Staged, Stop> {
    let mut staged = Staged { ctx, buffer: None };
    if unsafe { (*descriptor).result } != BYTES {
        return Ok(staged);
    }
    let decl = unsafe { &*descriptor.cast::<ByteCall>() };
    if !matches!((decl.offset, decl.length), (0, 32) | (32, 0))
        || decl.reserved != [0; 2]
        || !decl.call.new_kind.is_null()
        || decl.call.release
    {
        return Err(Stop::Boundary(b"invalid contained byte result"));
    }
    let at = (bits >> decl.offset) as u32 as usize;
    let len = (bits >> decl.length) as u32 as usize;
    let store = live
        .store
        .as_ref()
        .ok_or(Stop::Boundary(b"missing contained store"))?;
    let size = live.memory.data_size(store);
    if len > decl.cap as usize || at > size || len > size - at {
        return Err(Stop::Guest(u64::from(v4::MEMORY_OUT_OF_BOUNDS)));
    }
    // SAFETY: no guest slice spans a debit or checkpoint. Only this call
    // can enter the instance and the range was checked against its final size.
    unsafe {
        if !steps::take_many(ctx, (len as u64).div_ceil(16 << 10), site) {
            return Err(Stop::Recorded);
        }
        let data = if len == 0 {
            ptr::null_mut()
        } else {
            let block = block::allocate(
                &*ctx,
                (*ctx).current.payer(),
                Some(round8(len as u64)),
                len,
                8,
                block::PLAIN,
            )
            .map_err(Stop::Capacity)?;
            block
                .as_ptr()
                .copy_from_nonoverlapping(live.memory.data(store).as_ptr().add(at), len);
            block.as_ptr()
        };
        staged.buffer = Some(Buffer {
            data,
            len,
            capacity: len,
        });
        #[cfg(test)]
        if CANCEL_STAGED.take() {
            (*ctx)
                .cancel_requested
                .store(true, std::sync::atomic::Ordering::Release);
        }
        if !steps::contained_checkpoint(ctx, site) {
            return Err(Stop::Recorded);
        }
    }
    Ok(staged)
}
