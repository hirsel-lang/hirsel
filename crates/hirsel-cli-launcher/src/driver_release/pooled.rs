//! The production guest of a hosted start (DRV-4 2-3).
//!
//! [`PoolGuest`] dispatches the selected root, an export or a paired
//! primary's launch thunk, into the host pool as the root Unit of the start's
//! Execution, through the pool's one admission path. The root is a PACK-15
//! export, called as `(context, result_place, words...) -> u8` with one
//! 64-bit word per slot, as its [`RootAbi`] binds them. The guest
//! owns the launch until the root retires: Runner's `Opened` becomes the
//! provider's admitted ready transition, and a stop latched during the call
//! goes to the Execution.

use super::boundary::{DriverGuest, Session, Supply, Target};
use hirsel_core_layout::abi_layout::NATIVE_PLAIN;
use hirsel_core_layout::driver_abi::inventory::{
    GrantSlot, MAX_ROOT_WORDS, ResultLayout, RootAbi, SlotAbi,
};
use hirsel_rt_host::driver_host::{InputClass, LaunchCell, RootControl, Woke};
use hirsel_rt_host::entry::{grants::DriverExecution, hirsel_core_entry_grant};
use hirsel_rt_kernel::Context;
use hirsel_rt_kernel::object_abi::{hirsel_core_alloc, hirsel_core_free};
use hirsel_rt_kernel::process::{Config, Entry, MainResult, NOT_STARTED};
use hirsel_rt_kernel::run_stop::{EndReason, Execution, current_execution};
use hirsel_rt_kernel::units::HostPool;
use std::ptr::{self, NonNull};
use std::sync::{Arc, Mutex, PoisonError};

/// Why a selected root's shape refuses its inputs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AbiError {
    /// The selected export has no call shape.
    Unknown(String),
    /// The result place is not a plain place holding its tag.
    Result,
    /// Slot `0` disagrees with its input's class.
    Slot(usize),
    /// The shape has a different number of slots than the start's inputs.
    Slots { shape: usize, inputs: usize },
    /// The root takes more than [`MAX_ROOT_WORDS`] words.
    Arity(usize),
}

fn bind(abi: &RootAbi, inputs: &[Option<u64>]) -> Result<Vec<Bound>, AbiError> {
    let ResultLayout {
        size, align, tag, ..
    } = abi.result;
    if !align.is_power_of_two() || tag >= size || size > isize::MAX as u64 {
        return Err(AbiError::Result);
    }
    if abi.slots.len() != inputs.len() {
        return Err(AbiError::Slots {
            shape: abi.slots.len(),
            inputs: inputs.len(),
        });
    }
    if abi.slots.len() > MAX_ROOT_WORDS {
        return Err(AbiError::Arity(abi.slots.len()));
    }
    abi.slots
        .iter()
        .zip(inputs)
        .enumerate()
        .map(|(at, slot)| match slot {
            (&SlotAbi::Grant { kind, index }, None) => Ok(Bound::Grant {
                slot: at,
                kind,
                index,
            }),
            (SlotAbi::Provider | SlotAbi::Execution(_), &Some(word)) => Ok(Bound::Word(word)),
            _ => Err(AbiError::Slot(at)),
        })
        .collect()
}

#[derive(Clone, Copy)]
enum Bound {
    Grant { slot: usize, kind: u8, index: u32 },
    Word(u64),
}

/// How a root's one call ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Returned {
    Ok,
    Error,
    Status(u8),
    /// The core grant of slot `0` is missing from the root's configuration.
    Missing(usize),
    /// The result place does not fit the Execution's limit.
    Capacity,
}

/// What the trampoline needs for its one call.
struct Call {
    code: usize,
    result: ResultLayout,
    words: Vec<Bound>,
    signals: Arc<Signals>,
}

/// Admitted calls not yet entered, by the address of their Execution: the
/// root task may first run on any worker of the pool.
static CALLS: Mutex<Vec<(usize, Call)>> = Mutex::new(Vec::new());

fn take_call(execution: usize) -> Option<Call> {
    let mut calls = CALLS.lock().unwrap_or_else(PoisonError::into_inner);
    let at = calls.iter().position(|(owner, _)| *owner == execution)?;
    Some(calls.swap_remove(at).1)
}

/// The pool's root entry: it runs its own Execution's call.
unsafe extern "C" fn trampoline(
    context: *mut Context,
    config: *const Config,
    _: *mut MainResult,
) -> u8 {
    let Some(call) =
        current_execution().and_then(|execution| take_call(ptr::from_ref(execution).addr()))
    else {
        return NOT_STARTED;
    };
    // SAFETY: the guest checked `code` against the admitted image and bound
    // its words by the root's shape; the retirement callback keeps the image
    // and grants alive.
    let returned = unsafe { call_root(context, config, &call) };
    call.signals.note(|seen| seen.returned = Some(returned));
    match returned {
        Returned::Status(status) => status,
        Returned::Ok | Returned::Error => 0,
        Returned::Missing(_) | Returned::Capacity => NOT_STARTED,
    }
}

/// # Safety
/// `call.code` is a PACK-15 root of the loaded image taking exactly
/// `call.words` and initialising a `call.result` place on status zero.
unsafe fn call_root(context: *mut Context, config: *const Config, call: &Call) -> Returned {
    let mut words = [0u64; MAX_ROOT_WORDS];
    for (word, bound) in words.iter_mut().zip(&call.words) {
        *word = match *bound {
            Bound::Word(word) => word,
            Bound::Grant { slot, kind, index } => {
                // SAFETY: the pool pins the root's configuration.
                match unsafe { hirsel_core_entry_grant(config, kind, index as usize) } {
                    0 => return Returned::Missing(slot),
                    word => word,
                }
            }
        };
    }
    let ResultLayout {
        size,
        align,
        charge,
        tag,
    } = call.result;
    // SAFETY: the root's live Context; the layout was checked when bound.
    let allocation = unsafe {
        hirsel_core_alloc(
            context,
            ptr::null_mut(),
            size as usize,
            align as usize,
            charge,
            false,
            NATIVE_PLAIN,
        )
    };
    let Some(place) = NonNull::new(allocation.pointer) else {
        return Returned::Capacity;
    };
    // SAFETY: the fresh place is ours alone.
    unsafe { place.as_ptr().write_bytes(0, size as usize) };
    let code = ptr::with_exposed_provenance::<()>(call.code);
    // SAFETY: as this function's contract.
    let status = unsafe { invoke(code, context, place.as_ptr(), &words[..call.words.len()]) };
    let returned = match status {
        // SAFETY: status zero initialised the place; `tag < size`.
        0 if unsafe { *place.as_ptr().add(tag as usize) } != 0 => Returned::Error,
        0 => Returned::Ok,
        status => Returned::Status(status),
    };
    // SAFETY: the place is a plain block of exactly this charge. An `E` with
    // owned storage is the Execution's to reclaim at teardown.
    unsafe { hirsel_core_free(place, charge) };
    returned
}

macro_rules! arities {
    ($code:ident, $context:ident, $place:ident, $words:ident; $([$($w:ident)*])*) => {
        match *$words {
            $([$($w),*] => {
                // SAFETY: the caller's root takes exactly these words.
                unsafe {
                    let root: unsafe extern "C" fn(*mut Context, *mut u8 $(, arities!(@word $w))*) -> u8 =
                        std::mem::transmute::<*const (), _>($code);
                    root($context, $place $(, $w)*)
                }
            })*
            _ => NOT_STARTED,
        }
    };
    (@word $w:ident) => { u64 };
}

/// # Safety
/// `code` is a PACK-15 root taking `context`, `place` and exactly `words`.
unsafe fn invoke(code: *const (), context: *mut Context, place: *mut u8, words: &[u64]) -> u8 {
    arities!(code, context, place, words;
        []
        [a]
        [a b]
        [a b c]
        [a b c d]
        [a b c d e]
        [a b c d e f]
        [a b c d e f g]
        [a b c d e f g h]
        [a b c d e f g h i]
        [a b c d e f g h i j]
        [a b c d e f g h i j k]
        [a b c d e f g h i j k l]
        [a b c d e f g h i j k l m]
        [a b c d e f g h i j k l m n]
        [a b c d e f g h i j k l m n o]
        [a b c d e f g h i j k l m n o p]
    )
}

#[derive(Default)]
struct Seen {
    opened: bool,
    returned: Option<Returned>,
    ended: Option<Result<u8, EndReason>>,
}

struct Signals {
    cell: Arc<LaunchCell>,
    seen: Mutex<Seen>,
}

impl Signals {
    fn note(&self, change: impl FnOnce(&mut Seen)) {
        change(&mut self.seen.lock().unwrap_or_else(PoisonError::into_inner));
        self.cell.notify();
    }

    fn seen<R>(&self, read: impl FnOnce(&Seen) -> R) -> R {
        read(&self.seen.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// Where Runner's `Opened` for this start arrives.
#[derive(Clone)]
pub struct Opened(Arc<Signals>);

impl Opened {
    pub fn signal(&self) {
        self.0.note(|seen| seen.opened = true);
    }
}

/// The Execution's grant table and whatever must outlive its last Unit.
pub enum Grants {
    Caller(Config, Box<dyn Send>),
    Driver(DriverExecution),
}

/// Why a hosted start failed after selection.
#[derive(Debug, PartialEq, Eq)]
pub enum PoolError {
    /// A hosted start runs a selected export, never a direct process.
    NotExport,
    /// The selected root's shape refuses the start's inputs.
    Abi(AbiError),
    /// The pool refused the root.
    Admission(std::io::ErrorKind),
    /// The core grant of this slot is missing from the root's configuration.
    Grant(usize),
    /// The root's result place does not fit the Execution's limit.
    Capacity,
    /// The root returned its `Error`.
    Error,
    /// The root's run failed with this status, or ended without entering.
    Status(u8),
    Ended(EndReason),
}

/// One hosted start's guest.
pub struct PoolGuest<'p> {
    pool: &'p HostPool,
    execution: Arc<Execution>,
    grants: Option<Grants>,
    /// The loaded text base selection addresses are relative to.
    base: usize,
    /// The call shape of each root, sorted by key.
    roots: Vec<RootAbi>,
    /// The provider operations a designated input carries.
    operations: u64,
    signals: Arc<Signals>,
    stop: Box<dyn FnMut() + 'p>,
}

impl<'p> PoolGuest<'p> {
    /// `cell` is the cell the launch runs under; `stop` asks the Execution to
    /// stop once a stop is latched for the root.
    #[expect(clippy::too_many_arguments, reason = "one start's whole custody")]
    pub fn new(
        pool: &'p HostPool,
        execution: Arc<Execution>,
        grants: Grants,
        base: usize,
        roots: Vec<RootAbi>,
        operations: u64,
        cell: Arc<LaunchCell>,
        stop: impl FnMut() + 'p,
    ) -> (Self, Opened) {
        let signals = Arc::new(Signals {
            cell,
            seen: Mutex::default(),
        });
        let guest = Self {
            pool,
            execution,
            grants: Some(grants),
            base,
            roots,
            operations,
            signals: signals.clone(),
            stop: Box::new(stop),
        };
        (guest, Opened(signals))
    }
}

impl DriverGuest for PoolGuest<'_> {
    /// A provider's designated word; a core grant resolves at entry.
    type Input = Option<u64>;
    type Error = PoolError;

    fn input(
        &mut self,
        _: &GrantSlot,
        class: &InputClass,
        supply: &Supply<'_>,
    ) -> Option<Option<u64>> {
        match class {
            InputClass::Core => Some(None),
            InputClass::Execution(input) => match self.grants.as_ref()? {
                Grants::Driver(execution) => execution.word(*input).map(Some),
                Grants::Caller(..) => None,
            },
            InputClass::Provider { .. } => supply.designate(self.operations).ok().map(Some),
        }
    }

    fn run(
        &mut self,
        target: Target<'_>,
        inputs: Vec<Option<u64>>,
        session: &Session<'_>,
        control: &RootControl<'_>,
    ) -> Result<(), PoolError> {
        let Target::Export { key, address } = target else {
            return Err(PoolError::NotExport);
        };
        let abi = self
            .roots
            .binary_search_by(|root| root.key.as_str().cmp(key))
            .map(|at| &self.roots[at])
            .map_err(|_| PoolError::Abi(AbiError::Unknown(key.to_owned())))?;
        let words = bind(abi, &inputs).map_err(PoolError::Abi)?;
        let result = abi.result;
        let (config, held): (_, Box<dyn Send>) =
            match self.grants.take().expect("one run per start") {
                Grants::Caller(config, held) => (config, held),
                Grants::Driver(execution) => {
                    if !execution.matches(session.admitted(), abi) {
                        return Err(PoolError::Abi(AbiError::Unknown(key.to_owned())));
                    }
                    if let Some(request) = execution.stop_request() {
                        let owner = self.execution.clone();
                        self.stop = Box::new(move || request.request(&owner));
                    }
                    (execution.config(), Box::new(execution))
                }
            };
        let owner = Arc::as_ptr(&self.execution).addr();
        let call = Call {
            code: self.base + address as usize,
            result,
            words,
            signals: self.signals.clone(),
        };
        CALLS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((owner, call));
        let signals = self.signals.clone();
        let trampoline: Entry = trampoline;
        // SAFETY: admission placed `address` at a checked root of the loaded
        // image; the retirement callback holds the grants through the last
        // Unit.
        unsafe {
            self.pool.admit_entry(
                self.execution.clone(),
                config,
                trampoline,
                move |_, status| {
                    drop(take_call(owner));
                    drop(held);
                    signals.note(|seen| seen.ended = Some(status));
                },
            )
        }
        .map_err(|error| {
            drop(take_call(owner));
            PoolError::Admission(error.kind())
        })?;
        let mut published = false;
        let (returned, ended) = loop {
            let woke = control.wait(|| {
                self.signals
                    .seen(|seen| seen.ended.is_some() || (seen.opened && !published))
            });
            if woke == Woke::Stop {
                (self.stop)();
                continue;
            }
            let (opened, returned, ended) = self
                .signals
                .seen(|seen| (seen.opened, seen.returned, seen.ended));
            if let Some(ended) = ended {
                break (returned, ended);
            }
            if opened {
                published = true;
                control.ready();
            }
        };
        match (ended, returned) {
            (_, Some(Returned::Missing(slot))) => Err(PoolError::Grant(slot)),
            (_, Some(Returned::Capacity)) => Err(PoolError::Capacity),
            (Ok(0), Some(Returned::Ok)) => Ok(()),
            (Ok(0), Some(Returned::Error)) => Err(PoolError::Error),
            (Ok(0), _) => Err(PoolError::Status(NOT_STARTED)),
            (Ok(status), _) => Err(PoolError::Status(status)),
            (Err(end), _) => Err(PoolError::Ended(end)),
        }
    }
}
