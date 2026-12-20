use super::{
    Charges, Context, End, Error, Instance, Memory, ModuleV4, State, Stop, Store, continuation,
    guest,
    imports::{Crossing, Wrapper},
    round8, steps, v4,
};
use hirsel_core_contained::{
    admission::Allocator,
    continuation::GuestMemory,
    load::is_host_memory,
    wasmtime::{AsContextMut, StoreContextMut, Val},
};
use hirsel_rt_kernel::{causes, foreign::contained::Module};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, atomic::Ordering};

pub(super) type Policy = Allocator<'static>;
const INVALID: &[u8] = b"invalid contained allocator";
const GROW: u8 = 3;

#[repr(C)]
pub(super) struct Descriptor {
    pub(super) module: ModuleV4,
    pub(super) name: *const u8,
    pub(super) len: usize,
    pub(super) end: u64,
    pub(super) start: u32,
    pub(super) alignment: u32,
    pub(super) state_bytes: u32,
    pub(super) slot: u32,
    pub(super) place_inputs: u8,
    pub(super) grow: u8,
    pub(super) reserved: [u8; 6],
}

const _: () = {
    assert!(size_of::<Descriptor>() == 144);
    assert!(std::mem::offset_of!(Descriptor, name) == 96);
    assert!(std::mem::offset_of!(Descriptor, end) == 112);
    assert!(std::mem::offset_of!(Descriptor, place_inputs) == 136);
};

/// # Safety
/// The compiler pins a full Descriptor when the extension marker is set.
pub(super) unsafe fn policy(raw: *const Module) -> Result<Option<Policy>, Stop> {
    let module = unsafe { &*raw.cast::<ModuleV4>() };
    match module.reserved {
        [0, 0, 0, 0, 0, 0, 0] => return Ok(None),
        [1, 0, 0, 0, 0, 0, 0] => (),
        _ => return Err(Stop::Boundary(INVALID)),
    }
    let d = unsafe { &*raw.cast::<Descriptor>() };
    if d.place_inputs > 1
        || d.grow > 1
        || d.reserved != [0; 6]
        || d.start == 0
        || !d.alignment.is_power_of_two()
        || d.alignment < 8
        || !d.start.is_multiple_of(d.alignment)
        || u64::from(d.start) >= d.end
        || d.end > 1 << 32
        || (d.place_inputs == 1 && module.base.loan_area_len != 0)
        || !module
            .rows()
            .get(d.slot as usize)
            .is_some_and(|r| r.is_allocator())
    {
        return Err(Stop::Boundary(INVALID));
    }
    let heap_base = if d.len == 0 {
        ""
    } else {
        std::str::from_utf8(unsafe { std::slice::from_raw_parts(d.name, d.len) })
            .map_err(|_| Stop::Boundary(INVALID))?
    };
    Ok(Some(Policy {
        heap_base,
        start: d.start,
        end: d.end,
        alignment: d.alignment,
        state_bytes: d.state_bytes,
        slot: d.slot,
        place_inputs: d.place_inputs != 0,
        grow: d.grow != 0,
    }))
}

struct Storage {
    state: Box<[u64]>,
    ranges: BTreeMap<u64, u64>,
    input: Option<(u64, u64)>,
    charges: Charges,
}

pub(super) struct Heap {
    pub(super) policy: Policy,
    base: u32,
    storage: Mutex<Storage>,
}

impl Heap {
    pub(super) fn bind(
        store: &mut Store<State>,
        instance: Instance,
        memory: Memory,
        policy: Policy,
    ) -> Result<(), Stop> {
        let base = if policy.heap_base.is_empty() {
            0
        } else {
            let global = instance
                .get_global(&mut *store, policy.heap_base)
                .ok_or(Stop::Boundary(INVALID))?;
            let Val::I32(value) = global.get(&mut *store) else {
                return Err(Stop::Boundary(INVALID));
            };
            value as u32
        };
        if base as usize > memory.data_size(&*store) || base > policy.start {
            return Err(Stop::Boundary(INVALID));
        }
        let heap = store
            .data_mut()
            .heap
            .as_mut()
            .and_then(Arc::get_mut)
            .ok_or(Stop::Boundary(INVALID))?;
        heap.base = base;
        Ok(())
    }

    /// # Safety
    /// The current task owns the context. Finish these debits before any
    /// instance exists so abandonment cannot strand an unregistered Store.
    pub(super) unsafe fn new(
        ctx: *mut Context,
        policy: Policy,
        site: u64,
    ) -> Result<Arc<Self>, Stop> {
        let bytes = round8(u64::from(policy.state_bytes));
        if !unsafe { steps::take_many(ctx, bytes.div_ceil(16384), site) } {
            return Err(Stop::Recorded);
        }
        let payer = unsafe { (*ctx).current.payer() };
        // Logical bytes for the policy, resolved base and one call's loan range.
        let charge = bytes + 48 + 8 + 16;
        payer.admit(Some(charge)).map_err(Stop::Capacity)?;
        let mut charges = Charges::default();
        charges.held.push((payer, charge));
        let state = vec![0u64; bytes as usize / 8].into_boxed_slice();
        Ok(Arc::new(Self {
            policy,
            base: 0,
            storage: Mutex::new(Storage {
                state,
                ranges: BTreeMap::new(),
                input: None,
                charges,
            }),
        }))
    }

    fn storage(&self) -> std::sync::MutexGuard<'_, Storage> {
        self.storage
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// # Safety
    /// The parked task has exclusive use of the allocator. No lock, state
    /// reference or guest slice may span a wrapper invocation or a debit.
    unsafe fn dispatch(
        &self,
        ctx: *mut Context,
        crossing: &Crossing,
        invoke: Wrapper,
        previous: u32,
        mut memory: GuestMemory<'_>,
    ) -> Result<u32, End> {
        let last = crossing.words.last().ok_or(End::Boundary(INVALID))?;
        let n = crossing.words[0].load(Ordering::Relaxed);
        let flags = last.load(Ordering::Relaxed);
        let input = flags & 1;
        let resume = flags >> 1;
        let policy = self.policy;
        let mut args = [
            n,
            u64::from(policy.alignment),
            u64::from(self.base),
            input,
            resume,
            u64::from(previous),
        ];
        let mut out = u64::MAX;
        let state = self.storage().state.as_mut_ptr().cast();
        let prior = unsafe { (*ctx).causes.tail_ptr() };
        let status = unsafe {
            guest::scoped(ctx, &mut memory, |token| {
                invoke(
                    ctx,
                    state,
                    token,
                    args.as_mut_ptr(),
                    &mut out,
                    crossing.site,
                )
            })
        };
        if unsafe { (*ctx).causes.tail_ptr() } != prior {
            return Err(End::Recorded);
        }
        let status = status?;
        if out > u64::from(u32::MAX) {
            return Err(End::Boundary(INVALID));
        }
        match status {
            GROW if policy.grow && resume == 0 => (),
            v4::OK => {
                let ceiling = policy
                    .end
                    .min(memory.size().ok_or(End::Boundary(INVALID))? as u64);
                if out < u64::from(policy.start)
                    || !out.is_multiple_of(u64::from(policy.alignment))
                    || out > ceiling
                    || n > ceiling - out
                {
                    return Err(End::Boundary(b"contained allocation out of bounds"));
                }
                if n != 0 {
                    unsafe { self.reserve(ctx, out, out + n, input != 0, crossing.site)? };
                }
            }
            _ => return Err(End::Boundary(INVALID)),
        }
        last.store(out, Ordering::Relaxed);
        Ok(u32::from(status))
    }

    pub(super) fn finish_input(&self) {
        self.storage().input = None;
    }

    unsafe fn reserve(
        &self,
        ctx: *mut Context,
        start: u64,
        end: u64,
        input: bool,
        site: u64,
    ) -> Result<(), End> {
        let count = self.storage().ranges.len() as u64;
        if !unsafe { steps::take_many(ctx, 1 + u64::from((count + 1).ilog2()), site) } {
            return Err(End::Recorded);
        }
        {
            let mut storage = self.storage();
            // The intervals are disjoint. Only the last one starting
            // before end can intersect this request.
            if storage
                .ranges
                .range(..end)
                .next_back()
                .is_some_and(|(_, &limit)| limit > start)
                || storage.input.is_some_and(|(a, b)| start < b && end > a)
            {
                return Err(End::Boundary(b"overlapping contained allocation"));
            }
            if input {
                storage.input = Some((start, end));
                return Ok(());
            }
        }
        let payer = unsafe { (*ctx).current.payer() };
        let charge = size_of::<(u64, u64)>() as u64;
        if let Err(capacity) = payer.admit(Some(charge)) {
            unsafe { causes::record_capacity(&mut *ctx, capacity, site) };
            return Err(End::Recorded);
        }
        let mut storage = self.storage();
        storage.charges.hold(payer, charge);
        storage.ranges.insert(start, end);
        Ok(())
    }
}

/// # Safety
/// Only the owning task may dispatch. The Store inside the pinned frame
/// keeps the Heap alive through all dispatches, including during init.
pub(super) unsafe fn invoke<'a>(
    crossing: &'a Crossing,
    store: &Option<Store<State>>,
) -> impl FnMut(*mut Context, usize, u32, GuestMemory<'_>) -> Result<u32, End> + 'a + use<'a> {
    let heap = store
        .as_ref()
        .and_then(|s| s.data().heap.as_ref())
        .map(Arc::as_ptr);
    let mut ordinary = super::imports::invoke(crossing);
    move |ctx, slot, word, memory| {
        if let Some(heap) = heap
            && let heap = unsafe { &*heap }
            && slot == heap.policy.slot as usize
        {
            let invoke = crossing.rows[slot].invoke;
            return unsafe { heap.dispatch(ctx, crossing, invoke, word, memory) };
        }
        ordinary(ctx, slot, word, memory)
    }
}

pub(super) async fn allocate(
    mut store: StoreContextMut<'_, State>,
    slot: usize,
    n: u32,
    input: bool,
) -> Result<u32, Error> {
    let mut previous = 0;
    for resume in [false, true] {
        let words = &store.data().words;
        words[0].store(u64::from(n), Ordering::Relaxed);
        words[words.len() - 1].store(
            u64::from(input) | (u64::from(resume) << 1),
            Ordering::Relaxed,
        );
        let (reply, memory) =
            continuation::allocation_turn(store.as_context_mut(), slot, previous).await?;
        let words = &store.data().words;
        let value = words[words.len() - 1].load(Ordering::Relaxed) as u32;
        if reply == 0 {
            return Ok(value);
        }
        if reply != u32::from(GROW) || resume {
            break;
        }
        previous = match memory
            .grow_async(store.as_context_mut(), u64::from(value))
            .await
        {
            Ok(pages) => pages as u32,
            Err(error) if is_host_memory(&error) => return Err(error),
            Err(_) => u32::MAX,
        };
    }
    Err(Error::msg("invalid allocator reply"))
}
