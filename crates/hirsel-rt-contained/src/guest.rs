//! FFI-12 scoped memory intrinsics. No guest address leaves the engine.
use super::{Context, End, Instances, Trap, causes, foreign, round8, steps, tasks, v4};
use hirsel_core_contained::continuation::GuestMemory;
use hirsel_rt_kernel::{block, provider::Buffer};
use std::{
    cell::Cell,
    ffi::c_void,
    ptr,
    sync::atomic::{AtomicUsize, Ordering},
};

const INVALID: &[u8] = b"invalid contained guest memory";

#[derive(Default)]
pub(super) struct Slot(Cell<State>);

#[derive(Default, Clone, Copy)]
enum State {
    #[default]
    Idle,
    Ready {
        token: *mut c_void,
        memory: *mut c_void,
    },
    Borrowed,
    Bounds,
    Failed,
}

fn slot(ctx: &Context) -> Option<&Cell<State>> {
    let instances = ctx
        .contained
        .as_ref()?
        .instances
        .downcast_ref::<Instances>()?;
    Some(&instances.guest.0)
}

/// # Safety
/// The calling task pins the parked import and its context until the wrapper
/// returns. A nonlocal exit abandons the task and never uses this slot again.
pub(super) unsafe fn scoped(
    ctx: *mut Context,
    memory: &mut GuestMemory<'_>,
    invoke: impl FnOnce(*mut c_void) -> u8,
) -> Result<u8, End> {
    // A stack address alone could be reused by the next import.
    static NEXT: AtomicUsize = AtomicUsize::new(1);
    let id = NEXT
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
        .unwrap_or_else(|_| hirsel_rt_kernel::run_stop::stop_static(b"HostHandles"));
    let token = ptr::without_provenance_mut(id);
    // SAFETY: the task owns the slot. No Context borrow spans a wrapper or debit.
    unsafe {
        let active = slot(&*ctx).ok_or(End::Boundary(INVALID))?;
        if !matches!(active.get(), State::Idle) {
            return Err(End::Boundary(INVALID));
        }
        active.set(State::Ready {
            token,
            memory: ptr::from_mut(memory).cast(),
        });
        let result = invoke(token);
        match slot(&*ctx).ok_or(End::Boundary(INVALID))?.take() {
            State::Ready { .. } => Ok(result),
            // Stop the parked entry directly. Only an engine poll pays a trap surcharge.
            State::Bounds => Err(End::Engine(Trap::MemoryOutOfBounds.into())),
            State::Failed => Err(End::Recorded),
            _ => Err(End::Boundary(INVALID)),
        }
    }
}

pub(super) enum Failure {
    Invalid,
    Recorded,
}

/// # Safety
/// The current task owns its context and the operands of this intrinsic.
/// The operation may only touch its host range after admission.
pub(super) unsafe fn access(
    ctx: *mut Context,
    token: *mut c_void,
    at: u32,
    n: usize,
    site: u64,
    operation: impl FnOnce(&mut GuestMemory<'_>, usize, u64) -> Result<(), Failure>,
) -> u8 {
    let owner = tasks::current_context();
    if owner.is_null() {
        return v4::RECORDED_CAUSE;
    }
    // SAFETY: only the current context is dereferenced. Taking the token
    // excludes overlapping reborrows, including across a work checkpoint.
    unsafe {
        let state = slot(&*owner).map_or(State::Idle, Cell::get);
        if matches!(state, State::Bounds | State::Failed) {
            return v4::RECORDED_CAUSE;
        }
        let result = (|| {
            let State::Ready {
                token: issued,
                memory,
            } = state
            else {
                return Err(Failure::Invalid);
            };
            if ctx != owner || !(*owner).contained_active || token != issued {
                return Err(Failure::Invalid);
            }
            slot(&*owner).ok_or(Failure::Invalid)?.set(State::Borrowed);
            let memory = memory.cast::<GuestMemory<'_>>();
            let size = (*memory).size().ok_or(Failure::Invalid)? as u64;
            let at = u64::from(at);
            if at > size || n as u64 > size - at || n > u32::MAX as usize {
                return Ok(State::Bounds);
            }
            // The caller already paid the ordinary call step.
            if !steps::take_many(owner, (n as u64).div_ceil(16 << 10), site) {
                return Err(Failure::Recorded);
            }
            operation(&mut *memory, at as usize, size)?;
            Ok(state)
        })();
        let next = match result {
            Ok(next) => next,
            Err(error) => {
                if matches!(error, Failure::Invalid) {
                    foreign::fail(owner, site, INVALID);
                }
                State::Failed
            }
        };
        if !matches!(state, State::Idle)
            && let Some(active) = slot(&*owner)
        {
            if matches!(active.get(), State::Failed) {
                return v4::RECORDED_CAUSE;
            }
            active.set(next);
        }
        u8::from(!matches!(next, State::Ready { .. }))
    }
}

/// # Safety
/// The caller lends a writable result for the duration of this intrinsic.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_guest_size(
    ctx: *mut Context,
    token: *mut c_void,
    out: *mut u64,
    site: u64,
) -> u8 {
    unsafe {
        access(ctx, token, 0, 0, site, |_, _, size| {
            out.write(size);
            Ok(())
        })
    }
}

/// # Safety
/// The destination has room for n bytes, possibly uninitialized. The parked
/// memory has already validated the full range and cannot change size.
unsafe fn copy(
    memory: &mut GuestMemory<'_>,
    mut at: usize,
    mut dst: *mut u8,
    mut n: usize,
) -> Result<(), Failure> {
    // The continuation lends fixed-size reads. Bound the scratch on the task
    // stack and never read past the selected range, even at the last byte.
    macro_rules! chunks {
        ($width:literal) => {
            while n >= $width {
                let bytes = memory.read::<$width>(at).ok_or(Failure::Invalid)?;
                unsafe {
                    dst.copy_from_nonoverlapping(bytes.as_ptr(), $width);
                    dst = dst.add($width);
                }
                at += $width;
                n -= $width;
            }
        };
    }
    chunks!(1024);
    chunks!(64);
    chunks!(8);
    chunks!(1);
    Ok(())
}

/// # Safety
/// The caller lends an uninitialized Bytes result and owns it on success.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_guest_read(
    ctx: *mut Context,
    token: *mut c_void,
    at: u32,
    n: u32,
    out: *mut Buffer,
    site: u64,
) -> u8 {
    let len = n as usize;
    unsafe {
        access(ctx, token, at, len, site, |memory, start, _| {
            let data = if len == 0 {
                ptr::null_mut()
            } else {
                let charge = round8(u64::from(n));
                let payer = (*ctx).current.payer();
                let data = block::allocate(&*ctx, payer, Some(charge), len, 8, block::PLAIN)
                    .map_err(|capacity| {
                        causes::record_capacity(&mut *ctx, capacity, site);
                        Failure::Recorded
                    })?;
                if let Err(error) = copy(memory, start, data.as_ptr(), len) {
                    block::free_in(&*ctx, data, charge);
                    return Err(error);
                }
                data.as_ptr()
            };
            out.write(Buffer {
                data,
                len,
                capacity: len,
            });
            Ok(())
        })
    }
}

/// # Safety
/// The caller exclusively lends the initialized destination Bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_guest_read_into(
    ctx: *mut Context,
    token: *mut c_void,
    at: u32,
    dst: *mut Buffer,
    site: u64,
) -> u8 {
    unsafe {
        let Buffer { data, len, .. } = dst.read();
        access(ctx, token, at, len, site, |memory, start, _| {
            copy(memory, start, data, len)
        })
    }
}

/// # Safety
/// The caller pins the readable source Bytes for this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_guest_write(
    ctx: *mut Context,
    token: *mut c_void,
    at: u32,
    src: *const Buffer,
    site: u64,
) -> u8 {
    unsafe {
        let Buffer { data, len, .. } = src.read();
        access(ctx, token, at, len, site, |memory, start, _| {
            if len != 0 {
                memory
                    .write(start, std::slice::from_raw_parts(data, len))
                    .ok_or(Failure::Invalid)?;
            }
            Ok(())
        })
    }
}

macro_rules! word {
    ($ty:ty, $load:ident, $store:ident) => {
        /// # Safety
        /// The caller lends a writable result of the named width.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $load(
            ctx: *mut Context,
            token: *mut c_void,
            at: u32,
            out: *mut $ty,
            site: u64,
        ) -> u8 {
            unsafe {
                access(
                    ctx,
                    token,
                    at,
                    size_of::<$ty>(),
                    site,
                    |memory, start, _| {
                        let bytes = memory.read(start).ok_or(Failure::Invalid)?;
                        out.write(<$ty>::from_le_bytes(bytes));
                        Ok(())
                    },
                )
            }
        }

        /// # Safety
        /// The calling task owns its context and scoped callback.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $store(
            ctx: *mut Context,
            token: *mut c_void,
            at: u32,
            x: $ty,
            site: u64,
        ) -> u8 {
            unsafe {
                access(
                    ctx,
                    token,
                    at,
                    size_of::<$ty>(),
                    site,
                    |memory, start, _| {
                        memory
                            .write(start, &x.to_le_bytes())
                            .ok_or(Failure::Invalid)
                    },
                )
            }
        }
    };
}

word!(u32, hirsel_core_load_u32, hirsel_core_store_u32);
word!(u64, hirsel_core_load_u64, hirsel_core_store_u64);
