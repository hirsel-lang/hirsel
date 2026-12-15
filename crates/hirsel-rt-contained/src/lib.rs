//! FFI-12 to FFI-15: the contained engine, its bound imports and the calling
//! task's instances. Generated code reaches it only through the
//! `hirsel_core_contained_*` symbols here, in `imports` and in `owned`.
#![cfg(any(target_os = "linux", target_os = "macos"))]
#![deny(clippy::disallowed_methods)]

#[cfg(test)]
use measure::Counting;
#[cfg(test)]
hirsel_guard::install!(Counting);

use hirsel_core_contained::{
    load::{ImageEngine, is_host_memory},
    wasmtime::{
        Error, Instance, InstancePre, Linker, Memory, ResourceLimiterAsync, Store, Trap, Val,
    },
};
use hirsel_core_layout::abi_layout as abi;
use hirsel_rt_kernel::{
    Context, causes,
    foreign::{
        self, Run,
        contained::{Call, Operations, TaskInstances},
        handles::{Argument, InstanceKey, Operands},
    },
    funding::Payer,
    limit::Capacity,
};
use hirsel_rt_kernel::{steps, tasks};
use std::{
    any::Any,
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

mod driver;
mod exit_text;
mod image;
mod imports;
mod loans;
#[cfg(test)]
mod measure;
mod owned;
#[cfg(test)]
mod proof;
mod slots;

use image::{Image, RunEngine};
use imports::{Callback, Crossing, ModuleV3};
use loans::{ArgumentType, LoanLayout, is_loan, loan_bytes, round8};

#[derive(Default)]
struct Instances {
    live: HashMap<InstanceKey, Box<Live>>,
    pinned: HashMap<*const ModuleV3, InstanceKey>,
    callback: Callback,
}

impl Instances {
    #[expect(
        clippy::unwrap_used,
        reason = "a task's contained instances are Instances"
    )]
    fn of<'a>(context: &'a mut Context, module: &ModuleV3) -> &'a mut Self {
        context
            .contained
            .get_or_insert_with(|| TaskInstances {
                instances: Box::<Self>::default(),
                operations: module.base.operations,
            })
            .instances
            .downcast_mut::<Self>()
            .unwrap()
    }

    fn close(&mut self, key: InstanceKey, run: &Run) {
        run.handles.consume(key);
        self.remove(key);
    }

    fn remove(&mut self, key: InstanceKey) {
        self.live.remove(&key);
        self.pinned.retain(|_, binding| *binding != key);
    }
}

pub(crate) struct Live {
    store: Option<Store<State>>,
    instance: Instance,
    memory: Memory,
    words: imports::Words,
    module: *const ModuleV3,
}

/// `foreign.guest_exit(m, c)` ends the call as the trap `exit c` (FFI-12).
#[derive(Debug)]
struct Exit(u32);

impl std::fmt::Display for Exit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "exit {}", self.0)
    }
}

impl std::error::Error for Exit {}

/// A store's data: its crossing words and the bytes its instance holds
/// against the program's limits (FFI-13 Bytes). Dropping the store refunds
/// them.
pub(crate) struct State {
    exchange: hirsel_core_contained::continuation::Exchange,
    words: imports::Words,
    charges: Charges,
}

impl State {
    fn new(words: imports::Words) -> Self {
        Self {
            exchange: Default::default(),
            words,
            charges: Charges::default(),
        }
    }
}

impl Default for State {
    fn default() -> Self {
        Self::new(imports::words(&[]))
    }
}

#[derive(Default)]
pub(crate) struct Charges {
    held: Vec<(Payer, u64)>,
    refused: Option<Capacity>,
}

// SAFETY: charges move only with the task that owns their payers.
unsafe impl Send for Charges {}

/// Growth past the declared maximum fails as WebAssembly says, before any
/// admission, so it is no refusal of the limit.
#[async_trait::async_trait]
impl ResourceLimiterAsync for State {
    async fn memory_growing(
        &mut self,
        current: usize,
        desired: usize,
        maximum: Option<usize>,
    ) -> Result<bool, Error> {
        Ok(maximum.is_none_or(|maximum| desired <= maximum)
            && self.exchange.admit((desired - current) as u64).await?)
    }

    /// FFI-13 Bytes / FFI-14 Determinism: once `memory_growing` admitted the
    /// growth, a host refusal of the pages (`mprotect`/`mmap` `ENOMEM` or
    /// `OutOfMemory`) stops the run as `HostMemory`, never returning a
    /// nondeterministic −1 to the guest.
    fn memory_grow_failed(&mut self, error: Error) -> Result<(), Error> {
        if is_host_memory(&error) {
            return Err(error);
        }
        Ok(())
    }

    async fn table_growing(
        &mut self,
        current: usize,
        desired: usize,
        maximum: Option<usize>,
    ) -> Result<bool, Error> {
        Ok(maximum.is_none_or(|maximum| desired <= maximum)
            && self
                .exchange
                .admit(((desired - current) as u64).saturating_mul(8))
                .await?)
    }

    fn table_grow_failed(&mut self, error: Error) -> Result<(), Error> {
        if is_host_memory(&error) {
            return Err(error);
        }
        Ok(())
    }
}

fn unwrap_host<T>(result: Result<T, Error>) -> T {
    result.unwrap_or_else(|error| {
        if is_host_memory(&error) {
            hirsel_rt_kernel::run_stop::stop_static(b"HostMemory");
        }
        std::process::abort()
    })
}

impl Drop for Charges {
    fn drop(&mut self) {
        for (payer, bytes) in self.held.drain(..) {
            payer.refund(bytes);
        }
    }
}

use hirsel_core_contained::continuation::{self, Stop as End};

enum Stop {
    Trap(Error),
    Capacity(Capacity),
    Recorded,
    Boundary(&'static [u8]),
}

/// The caller pins the task, store, typed descriptor and all operands. The
/// entry dispatches its imports through `crossing`.
macro_rules! metered {
    ($context:expr, $store:expr, $crossing:expr, $initial:expr, $entry:expr) => {{
        let store = &mut $store;
        let crossing: &Crossing = $crossing;
        let mut invoke = imports::invoke(crossing);
        let mut task = driver::Task {
            context: $context,
            site: crossing.site,
            callback: Some(&mut invoke),
        };
        continuation::drive(store, &mut task, $entry).map_err(|end| match end {
            End::Recorded => Stop::Recorded,
            End::Boundary(text) => Stop::Boundary(text),
            End::Engine(error) if is_host_memory(&error) => {
                drop(store.take());
                hirsel_rt_kernel::run_stop::stop_static(b"HostMemory")
            }
            End::Engine(error) if $initial && !error.is::<Trap>() => {
                match store
                    .as_mut()
                    .and_then(|s| s.data_mut().charges.refused.take())
                {
                    Some(capacity) => Stop::Capacity(capacity),
                    None => Stop::Trap(error),
                }
            }
            End::Engine(error) => Stop::Trap(error),
        })
    }};
}

/// FFI-13: instantiation runs `_initialize`, each a metered entry. A refusal
/// or trap makes no instance, and the store's charges are refunded.
///
/// # Safety
/// The current task pins its context and owns this store.
#[expect(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "the run engine is a RunEngine and an admitted module exports its memory"
)]
unsafe fn instantiate(
    context: *mut Context,
    module: &ModuleV3,
    image: &Image,
    key: InstanceKey,
    host_state: *mut std::ffi::c_void,
    site: u64,
) -> Result<(), Stop> {
    let pre = &image.prepared;
    // SAFETY: initialization may invoke imports before the instance is live.
    Instances::of(unsafe { &mut *context }, module);
    let rows = module.rows();
    let state = State::new(imports::words(rows));
    let crossing = Crossing {
        rows,
        words: state.words.clone(),
        state: host_state,
        site,
    };
    let mut store = Store::new(pre.module().engine(), state);
    store.limiter_async(|state| state);
    unwrap_host(continuation::configure(&mut store));
    let mut store = Some(store);
    // SAFETY: as above.
    let instance = unsafe {
        metered!(context, store, &crossing, true, async |s| pre
            .instantiate_async(s)
            .await)?
    };
    let memory = instance
        .get_memory(store.as_mut().unwrap(), "memory")
        .expect("an admitted module exports its memory");
    store
        .as_mut()
        .unwrap()
        .data_mut()
        .exchange
        .bind(memory, (key.id, key.generation));
    if let Some(initialize) = instance.get_func(store.as_mut().unwrap(), "_initialize") {
        // SAFETY: as above.
        unsafe {
            metered!(context, store, &crossing, false, async |s| initialize
                .call_async(s, &[], &mut [])
                .await)?
        };
    }
    let live = Box::new(Live {
        store,
        instance,
        memory,
        words: crossing.words,
        module,
    });
    // SAFETY: all guest entries are settled and the task owns the new key.
    unsafe { Instances::of(&mut *context, module).live.insert(key, live) };
    Ok(())
}

enum TrapText {
    Static(&'static [u8]),
    Exit(exit_text::ExitText),
}

/// FFI-14 closed trap map. Other Wasmtime `Trap` variants belong to unadmitted
/// features or disabled epochs; limiter refusals and host memory stops end
/// before reaching this map.
fn trap_text(error: &Error) -> TrapText {
    if let Some(Exit(code)) = error.downcast_ref::<Exit>() {
        return TrapText::Exit(exit_text::format_exit(*code));
    }
    let text: &'static [u8] = match error.downcast_ref::<Trap>() {
        Some(Trap::UnreachableCodeReached) => b"contained trap: unreachable",
        Some(Trap::MemoryOutOfBounds) => b"contained trap: memory out of bounds",
        Some(Trap::TableOutOfBounds) => b"contained trap: table out of bounds",
        Some(Trap::IndirectCallToNull) => b"contained trap: indirect call to null",
        Some(Trap::BadSignature) => b"contained trap: bad signature",
        Some(Trap::IntegerOverflow) => b"contained trap: integer overflow",
        Some(Trap::IntegerDivisionByZero) => b"contained trap: integer division by zero",
        Some(Trap::BadConversionToInteger) => b"contained trap: bad conversion to integer",
        Some(Trap::StackOverflow) => b"contained trap: stack overflow",
        Some(Trap::OutOfFuel) => b"contained trap: out of fuel",
        // Closed under Wasmtime 48.0.10 + ADMITTED_FEATURES + HostMemory stops above.
        _ => std::process::abort(),
    };
    TrapText::Static(text)
}

/// # Safety
/// The current task owns `context`; `call` runs on its host stack.
unsafe fn host<T>(site: u64, call: impl FnOnce() -> T) -> T {
    #[cfg(not(feature = "prof"))]
    let _ = site;
    // SAFETY: the contained call is synchronous and pins its operands.
    unsafe {
        tasks::on_host_stack(
            true,
            #[cfg(feature = "prof")]
            site,
            call,
        )
    }
}

/// # Safety
/// The descriptor's type row has `count` entries.
unsafe fn types(call: &Call) -> &[ArgumentType] {
    if call.count == 0 {
        &[]
    } else {
        // SAFETY: as above.
        unsafe { std::slice::from_raw_parts(call.types.cast(), call.count) }
    }
}

/// Ask the module for its loan area and copy the loans in. The outer
/// error is a trap; the inner one refuses the call with the instance kept.
///
/// # Safety
/// The loans' Hirsel bytes are live and pinned.
#[expect(
    clippy::expect_used,
    clippy::unreachable,
    reason = "an admitted module exports its loan area as [i32] -> [i32]"
)]
unsafe fn lend(
    context: *mut Context,
    live: &mut Live,
    module: &ModuleV3,
    types: &[ArgumentType],
    arguments: *const Argument,
    layout: LoanLayout,
    crossing: &Crossing,
) -> Result<Result<u32, &'static [u8]>, Stop> {
    let Some(last_offset) = layout.last_offset else {
        return Ok(Ok(0));
    };
    // SAFETY: the descriptor names a static export name.
    #[expect(
        clippy::disallowed_methods,
        reason = "the descriptor's export name is compiler-emitted from a Hirsel identifier, UTF-8 by construction"
    )]
    let name = unsafe {
        std::str::from_utf8_unchecked(std::slice::from_raw_parts(
            module.base.loan_area,
            module.base.loan_area_len,
        ))
    };
    let loan_area = live
        .instance
        .get_func(live.store.as_mut().expect("idle store"), name)
        .expect("an admitted module exports its loan area");
    let mut area = [Val::I32(0)];
    let total_word = [Val::I32(layout.total as i32)];
    // SAFETY: as above.
    unsafe {
        metered!(context, live.store, crossing, false, async |s| loan_area
            .call_async(s, &total_word, &mut area)
            .await)?
    };
    let Val::I32(area) = area[0] else {
        unreachable!("loan_area is [i32] -> [i32]")
    };
    let area = area as u32;
    let size = live
        .memory
        .data_size(live.store.as_ref().expect("idle store")) as u64;
    let base = u64::from(area);
    if area == 0
        || area % 8 != 0
        || base + layout.total > size
        || base + last_offset > u64::from(u32::MAX)
    {
        return Ok(Err(b"contained loan area out of bounds"));
    }
    let memory = live
        .memory
        .data_mut(live.store.as_mut().expect("idle store"));
    // SAFETY: the loan area has been checked and the Hirsel ranges are pinned.
    unsafe { loans::copy_in(memory, area, types, arguments) };
    Ok(Ok(area))
}

fn canonical_f32(bits: u32) -> u32 {
    if bits & 0x7fff_ffff > 0x7f80_0000 {
        0x7fc0_0000
    } else {
        bits
    }
}

fn canonical_f64(bits: u64) -> u64 {
    if bits & 0x7fff_ffff_ffff_ffff > 0x7ff0_0000_0000_0000 {
        0x7ff8_0000_0000_0000
    } else {
        bits
    }
}

/// Enter the function and return its result bits, after the final checkpoint.
///
/// # Safety
/// As [`lend`]; handle words hold their resolved pointers.
#[expect(
    clippy::expect_used,
    clippy::unreachable,
    reason = "the compiler emits only admitted argument types and exports"
)]
unsafe fn enter(
    context: *mut Context,
    live: &mut Live,
    call: &Call,
    types: &[ArgumentType],
    arguments: *const Argument,
    area: u32,
    crossing: &Crossing,
) -> Result<u64, Stop> {
    let mut params = Vec::with_capacity(types.len() + 2);
    let mut at = u64::from(area);
    for (i, &[ty, element]) in types.iter().enumerate() {
        // SAFETY: every row has its first word initialized. The slot leaves
        // the second word of a scalar alone.
        let (row, word) = unsafe {
            let row = arguments.add(i).cast::<u64>();
            (row, row.read())
        };
        match ty {
            abi::CONTAINED_ARG_U8 | abi::CONTAINED_ARG_U16 | abi::CONTAINED_ARG_U32 => {
                params.push(Val::I32(word as u32 as i32));
            }
            abi::CONTAINED_ARG_I8 => params.push(Val::I32(i32::from(word as u8 as i8))),
            abi::CONTAINED_ARG_I16 => params.push(Val::I32(i32::from(word as u16 as i16))),
            abi::CONTAINED_ARG_I32 => params.push(Val::I32(word as u32 as i32)),
            abi::CONTAINED_ARG_I64 => params.push(Val::I64(word as i64)),
            abi::CONTAINED_ARG_F32 => params.push(Val::F32(canonical_f32(word as u32))),
            abi::CONTAINED_ARG_F64 => params.push(Val::F64(canonical_f64(word))),
            ty if is_loan(ty) => {
                // SAFETY: a loan's second word is its element count.
                let len = unsafe { row.add(1).read() };
                params.extend([Val::I32(at as i32), Val::I32(len as i32)]);
                at += round8(loan_bytes(element, len));
            }
            abi::CONTAINED_ARG_HANDLE => {
                // SAFETY: operand preflight resolved the handle into its second word.
                params.push(Val::I32(unsafe { row.add(1).read() } as i32));
            }
            _ => unreachable!("contained argument type"),
        }
    }
    // SAFETY: the descriptor names a static export name.
    #[expect(
        clippy::disallowed_methods,
        reason = "the descriptor's export name is compiler-emitted from a Hirsel identifier, UTF-8 by construction"
    )]
    let name = unsafe {
        std::str::from_utf8_unchecked(std::slice::from_raw_parts(call.name, call.name_len))
    };
    let function = live
        .instance
        .get_func(live.store.as_mut().expect("idle store"), name)
        .expect("an admitted module exports each reached function");
    let mut results = [Val::I32(0)];
    let results = &mut results[..usize::from(call.result != abi::CONTAINED_RESULT_UNIT)];
    // SAFETY: as above.
    unsafe {
        metered!(context, live.store, crossing, false, async |s| function
            .call_async(s, &params, results)
            .await)?
    };
    let bits = match results.first() {
        None => 0,
        Some(Val::I32(value)) => u64::from(*value as u32),
        Some(Val::I64(value)) => *value as u64,
        Some(Val::F32(bits)) => u64::from(canonical_f32(*bits)),
        Some(Val::F64(bits)) => canonical_f64(*bits),
        Some(_) => unreachable!("an admitted export's result type"),
    };
    Ok(bits)
}

/// FFI-12: the call's single publication, once delivery has accepted the
/// result. Every exclusive loan is copied back and the result written.
///
/// # Safety
/// As [`enter`], with the loan area unchanged since it returned.
#[expect(clippy::expect_used, reason = "a returned call leaves its store idle")]
unsafe fn publish(
    live: &Live,
    types: &[ArgumentType],
    arguments: *const Argument,
    area: u32,
    result: *mut u64,
    value: u64,
) {
    let memory = live.memory.data(live.store.as_ref().expect("idle store"));
    // SAFETY: the checked linear-memory ranges remain valid because Wasm cannot
    // shrink memory. The Hirsel destinations are still pinned and exclusive.
    unsafe {
        loans::copy_back(memory, area, types, arguments);
        result.write(value);
    }
}

/// FFI-13: discard the instance, orphaning its handles, and end the call
/// with its trap, `OutOfTime` or `Capacity`. Dropping the instance refunds
/// its memory charge.
///
/// # Safety
/// The current task owns its prepaid cause cell.
#[expect(clippy::expect_used, reason = "an OutOfTime stop has a current bound")]
unsafe fn stopped(
    context: *mut Context,
    operands: Operands,
    entered: bool,
    stop: Stop,
    site: u64,
    quiet: bool,
) -> u8 {
    // SAFETY: the pinned run owns the table.
    let table = unsafe { &*operands.table };
    if entered {
        table.orphan(operands.instance, operands.result.is_some());
    } else {
        // SAFETY: the call was prepared and never issued.
        unsafe { operands.rollback() }
    }
    // SAFETY: as above.
    unsafe { report(context, stop, site, quiet) }
}

/// # Safety
/// The current task owns its prepaid cause cell.
unsafe fn report(context: *mut Context, stop: Stop, site: u64, quiet: bool) -> u8 {
    // SAFETY: as above.
    unsafe {
        match stop {
            Stop::Trap(error) => {
                let text = trap_text(&error);
                if !quiet {
                    match text {
                        TrapText::Static(bytes) => foreign::fail(context, site, bytes),
                        TrapText::Exit(exit) => {
                            foreign::fail_inline(context, site, exit.as_bytes())
                        }
                    }
                }
            }
            Stop::Recorded => {}
            Stop::Boundary(text) if !quiet => foreign::fail(context, site, text),
            Stop::Boundary(_) => {}
            Stop::Capacity(capacity) if !quiet => {
                causes::record_capacity(&mut *context, capacity, site)
            }
            Stop::Capacity(_) => {}
        }
    }
    1
}

/// The instance a call enters: the task's binding of a static module, a fresh
/// instance of its image for this call alone, an owned instance, or a fresh
/// instance of a replaceable image.
enum Target<'a> {
    Task,
    PerCall,
    Owned(InstanceKey),
    Fresh(&'a Image),
}

const MODE_MISMATCH: &[u8] = b"contained instance mode mismatch";

/// The contained call. Zero on success, with the result written; one on
/// failure, with the cause recorded unless `quiet`.
///
/// # Safety
/// As `hirsel_core_contained_call_v3`.
unsafe fn call(
    context: *mut Context,
    call: &Call,
    state: *mut std::ffi::c_void,
    arguments: *mut Argument,
    result: *mut u64,
    site: u64,
    quiet: bool,
    target: Target<'_>,
) -> u8 {
    // SAFETY: the generated slot pins the run, descriptor and operands.
    unsafe {
        let _guard = match driver::Guard::enter(context, call.release, site) {
            Ok(guard) => guard,
            Err(End::Boundary(text)) if !quiet => {
                foreign::fail(context, site, text);
                return 1;
            }
            Err(_) => return 1,
        };
        let run = &*(*context).foreign.cast::<Run>();
        // SAFETY: a v3 call descriptor names a v3 module (FFI-15).
        let module = &*call.module.cast::<ModuleV3>();
        let pinned = std::ptr::from_ref(module);
        let per_call = matches!(target, Target::PerCall | Target::Fresh(_));
        let image = move || unwrap_host(host(site, || RunEngine::of(context).pinned(module)));
        let (key, fresh) = match target {
            Target::Owned(key) => (key, None),
            Target::Fresh(image) => (image.instance(), Some(image)),
            Target::PerCall => {
                let image = image();
                (image.instance(), Some(image))
            }
            Target::Task => match Instances::of(&mut *context, module)
                .pinned
                .get(&pinned)
                .copied()
            {
                Some(key) => (key, None),
                None => {
                    let image = image();
                    (image.instance(), Some(image))
                }
            },
        };
        let refuse = move |text: &'static [u8]| {
            if !quiet {
                foreign::fail(context, site, text);
            }
            1
        };
        if per_call && !call.new_kind.is_null() {
            return refuse(b"contained handle requires an owned instance");
        }
        if fresh.is_none()
            && Instances::of(&mut *context, module)
                .live
                .get(&key)
                .is_none_or(|live| !std::ptr::eq(live.module, module))
        {
            return refuse(b"foreign instance discarded");
        }
        let types = types(call);
        let operands = Operands {
            table: &raw const run.handles,
            arguments,
            parameters: call.parameters,
            count: call.count,
            result: call.new_kind.as_ref(),
            release: call.release,
            instance: key,
        };
        let status = operands.prepare(context, site);
        if status != 0 {
            return if quiet {
                1
            } else {
                foreign::refuse(context, site, status)
            };
        }
        let Some(layout) = LoanLayout::new(types, arguments) else {
            operands.rollback();
            return refuse(b"contained loans exceed linear memory");
        };
        if !steps::take_many(context, layout.steps, site) {
            operands.rollback();
            return 1;
        }
        if let Some(image) = fresh {
            if let Err(stop) = instantiate(context, module, image, key, state, site) {
                return stopped(context, operands, false, stop, site, quiet);
            }
            if !per_call {
                Instances::of(&mut *context, module)
                    .pinned
                    .insert(pinned, key);
            }
        }
        // The guard excludes nested entries. Callbacks touch only the separate
        // callback field, and abandonment leaves the box in task custody.
        let Some(live) = Instances::of(&mut *context, module).live.get_mut(&key) else {
            std::process::abort()
        };
        let crossing = Crossing {
            rows: module.rows(),
            words: live.words.clone(),
            state,
            site,
        };
        let area = match lend(context, live, module, types, arguments, layout, &crossing) {
            Ok(Ok(area)) => area,
            Ok(Err(text)) => {
                operands.rollback();
                if per_call {
                    Instances::of(&mut *context, module).close(key, run);
                }
                return refuse(text);
            }
            Err(stop) => {
                Instances::of(&mut *context, module).remove(key);
                return stopped(context, operands, true, stop, site, quiet);
            }
        };
        operands.issue();
        match enter(context, live, call, types, arguments, area, &crossing) {
            Ok(bits) => {
                let outcome = operands.deliver(bits);
                if outcome.status == 0 {
                    publish(live, types, arguments, area, result, outcome.value);
                }
                if per_call {
                    Instances::of(&mut *context, module).close(key, run);
                }
                if outcome.status == 0 {
                    0
                } else if quiet {
                    1
                } else {
                    foreign::refuse(context, site, outcome.status)
                }
            }
            Err(stop) => {
                Instances::of(&mut *context, module).remove(key);
                stopped(context, operands, true, stop, site, quiet)
            }
        }
    }
}

/// FFI-6's mechanical release of a live contained handle, after its
/// resource's finalizer. Its result and any failure are discarded.
///
/// # Safety
/// The current finalizer exclusively owns its resource and context.
unsafe fn release(context: *mut Context, release: &Call, ordinal: u64, key: InstanceKey) {
    debug_assert_eq!(release.count, 1);
    let mut argument: Argument = [ordinal, 0];
    let mut result = 0;
    // SAFETY: the sole argument and result live through the call.
    unsafe {
        call(
            context,
            release,
            std::ptr::null_mut(),
            &raw mut argument,
            &raw mut result,
            0,
            true,
            Target::Owned(key),
        )
    };
}

/// FFI-13: when its task ends, after its finalizers, the task's instances
/// are dropped and their handles consumed with no release.
#[expect(
    clippy::unwrap_used,
    reason = "a task's contained instances are Instances"
)]
unsafe fn end_task(instances: Box<dyn Any>, run: *const std::ffi::c_void) {
    let run = unsafe { &*run.cast::<Run>() };
    let instances = instances.downcast::<Instances>().unwrap();
    for (key, _) in instances.live {
        run.handles.consume(key);
    }
}

#[unsafe(no_mangle)]
pub static hirsel_core_contained_ops: Operations = Operations { release, end_task };

/// The Hirsel-side entry to a contained call, FFI-12's protocol over
/// FFI-6's handle table. `state` is borrowed strictly for this single call,
/// forwarded to each reverse wrapper invoked during it, and never retained by
/// the instance; stateless calls pass null (FFI-12, FFI-15). `instance`
/// selects an owned instance and is null in every other mode.
///
/// # Safety
/// Context belongs to the current foreign-enabled run. The checked
/// descriptor, its v3 module and the module's rows are static. When non-null,
/// `state` is exclusively borrowed and pinned through the call for the
/// module's reverse wrappers. The argument words and loans remain live and
/// pinned through the call. The result word is an exclusive destination,
/// written only on success.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_contained_call_v3(
    context: *mut Context,
    descriptor: *const Call,
    state: *mut std::ffi::c_void,
    instance: *const InstanceKey,
    arguments: *mut Argument,
    result: *mut u64,
    site: u64,
) -> u8 {
    use abi::contained_v3 as v3;
    // SAFETY: as above.
    unsafe {
        hirsel_rt_kernel::process::deny_describe_capability(context);
        let call = &*descriptor;
        let module = &*call.module.cast::<ModuleV3>();
        let target = match (module.mode, instance.as_ref()) {
            (v3::MODE_TASK, None) => Target::Task,
            (v3::MODE_PER_CALL, None) => Target::PerCall,
            (v3::MODE_OWNED, Some(&key)) => Target::Owned(key),
            _ => {
                foreign::fail(context, site, MODE_MISMATCH);
                return 1;
            }
        };
        self::call(context, call, state, arguments, result, site, false, target)
    }
}

/// A contained kind's `release` thunk, never entered: its handles are
/// released through [`release`].
///
/// # Safety
/// None; it aborts.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_contained_thunk(_: *mut u64) -> u64 {
    std::process::abort()
}

#[cfg(test)]
mod tests {
    use super::*;
    use hirsel_core_contained::wasmtime::OutOfMemory;
    use std::process::Command;

    #[expect(
        clippy::disallowed_methods,
        reason = "a test runs the program it built, under the selected ARM runner when there is one"
    )]
    fn child() -> Command {
        let executable = std::env::current_exe().unwrap();
        #[cfg(target_arch = "aarch64")]
        {
            let runner = std::env::var_os("HIRSEL_QEMU_AARCH64")
                .expect("ARM runtime tests require an explicit HIRSEL_QEMU_AARCH64");
            let sysroot = std::env::var_os("HIRSEL_AARCH64_SYSROOT")
                .expect("ARM runtime tests require an explicit HIRSEL_AARCH64_SYSROOT");
            let mut command = Command::new(runner);
            command.arg("-L").arg(sysroot).arg(executable);
            command
        }
        #[cfg(not(target_arch = "aarch64"))]
        Command::new(executable)
    }

    #[test]
    fn crossing_allocations_are_constant() {
        // The global allocator also sees other test threads in this process.
        let output = child()
            .args([
                "--ignored",
                "--exact",
                "measure::import_floor",
                "--test-threads=1",
                "--nocapture",
            ])
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        let stdout = String::from_utf8(output.stdout).unwrap();
        assert!(stdout.contains("verified 900 entries"), "{stdout}");
    }

    #[test]
    fn import_crossing_allocations_are_constant() {
        // The global allocator also sees other test threads in this process.
        let output = child()
            .args([
                "--ignored",
                "--exact",
                "imports::tests::crossing_allocations_child",
                "--test-threads=1",
                "--nocapture",
            ])
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        assert!(String::from_utf8_lossy(&output.stdout).contains("crossings allocate nothing"));
    }

    #[test]
    #[ignore = "isolated host-memory grow refusal, invoked by the named parent"]
    fn memory_grow_host_oom_child() {
        let mut state = State::default();
        unwrap_host(state.memory_grow_failed(Error::from(OutOfMemory::new(64 << 10))));
        panic!("memory_grow_failed returned on OutOfMemory");
    }

    #[test]
    fn memory_grow_failed_stops_on_host_memory_only() {
        let mut state = State::default();
        assert!(
            state
                .memory_grow_failed(Error::msg("Memory maximum size exceeded"))
                .is_ok()
        );
        let output = child()
            .args([
                "--ignored",
                "--exact",
                "tests::memory_grow_host_oom_child",
                "--test-threads=1",
            ])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(102), "{output:?}");
        assert_eq!(output.stderr, b"run stop: HostMemory\n");
    }
}
