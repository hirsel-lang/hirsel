//! A single store-local rendezvous. Only the polling stack can run Wasm.
//! Only the embedding stack can spend steps or switch tasks.
use crate::ledger::{GRANULE, Ledger};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU64, Ordering},
};
use std::task::{Context, Poll, Waker};
use wasmtime::{AsContextMut, Caller, Error, Memory, Store, StoreContextMut, Trap};

#[derive(Debug)]
pub enum Stop {
    Recorded,
    Boundary(&'static [u8]),
    /// Only a normally completed import may request either stop. Neither
    /// enters the engine trap ledger or resumes the guest with a reply.
    RequestExit(u32),
    RequestTrap,
    Engine(Error),
}

impl From<Error> for Stop {
    fn from(error: Error) -> Self {
        Self::Engine(error)
    }
}

pub trait Host {
    type Charges: Default;
    /// Pin the frame and register its destruction for dispatcher takeover.
    /// # Safety
    /// The caller must not let frame references span abandonment or escape.
    unsafe fn scoped<F, R>(&mut self, frame: F, run: impl FnOnce(&mut Self, *mut F) -> R) -> R;
    /// A refusal may switch tasks. Only borrow the charge list afterwards.
    fn admit(&mut self, bytes: u64) -> impl FnOnce(&mut Self::Charges) -> bool;
    fn on_stack<R>(&self, f: impl FnOnce() -> R) -> R;
    /// Poll synchronously on the engine stack, only from the owning task.
    fn access_poll(&self) -> impl Fn(&mut dyn FnMut()) + use<Self>;
    fn remaining(&self) -> Option<u64>;
    fn debit(&mut self, n: u64) -> Result<(), Stop>;
    fn checkpoint(&mut self) -> Result<(), Stop>;
    fn dispatch(&mut self, slot: usize, word: u32, bytes: GuestMemory<'_>) -> Result<u32, Stop>;
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Invocation {
    instance: (u64, u64),
    nonce: u64,
}

enum Access {
    Size,
    Read(usize, *mut [u8]),
    Write(usize, *const [u8]),
}

// SAFETY: the host buffer is pinned exclusively for one synchronous poll.
// Only that poll may dereference it, and no guest address leaves the fiber.
unsafe impl Send for Access {}

impl Access {
    unsafe fn apply(self, bytes: &mut [u8]) -> Option<usize> {
        match self {
            Self::Size => return Some(bytes.len()),
            Self::Read(at, dst) => {
                let src = bytes.get(at..)?.get(..dst.len())?;
                // SAFETY: the requesting task lends the destination until poll returns.
                unsafe { (&mut *dst).copy_from_slice(src) };
            }
            Self::Write(at, src) => {
                let dst = bytes.get_mut(at..)?.get_mut(..src.len())?;
                // SAFETY: the requesting task pins the source until poll returns.
                dst.copy_from_slice(unsafe { &*src });
            }
        }
        Some(0)
    }
}

enum Turn {
    Idle,
    Admit(u64),
    Fuel(u64),
    Import(u64, usize, u32, Invocation),
    Access(Invocation, Access),
    Copied(Option<usize>),
    Reply(u64, u32),
    Stop,
}

type Cell = Arc<Mutex<Turn>>;

fn replace(cell: &Cell, next: Turn) -> Turn {
    std::mem::replace(
        &mut *cell
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
        next,
    )
}

fn exchange(cell: &Cell, request: impl FnOnce() -> Turn) -> Poll<Result<(u64, u32), Error>> {
    let mut turn = cell
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    match std::mem::replace(&mut *turn, Turn::Idle) {
        Turn::Idle => {
            *turn = request();
            Poll::Pending
        }
        Turn::Reply(fuel, word) => Poll::Ready(Ok((fuel, word))),
        _ => Poll::Ready(Err(Error::msg("entry stopped"))),
    }
}

pub struct Exchange {
    cell: Cell,
    memory: Option<Memory>,
    instance: (u64, u64),
    nonce: AtomicU64,
}

impl Default for Exchange {
    fn default() -> Self {
        Self {
            cell: Arc::new(Mutex::new(Turn::Idle)),
            memory: None,
            instance: (0, 0),
            nonce: AtomicU64::new(0),
        }
    }
}

pub trait Owner: Send + 'static {
    type Charges: Default;
    fn charges(&mut self) -> &mut Self::Charges;
    fn exchange(&self) -> &Exchange;
}

impl Exchange {
    pub async fn admit(&self, bytes: u64) -> Result<bool, Error> {
        if bytes == 0 {
            return Ok(true);
        }
        let (_, allowed) =
            std::future::poll_fn(|_| exchange(&self.cell, || Turn::Admit(bytes))).await?;
        Ok(allowed != 0)
    }

    pub fn bind(&mut self, memory: Memory, instance: (u64, u64)) {
        self.instance = instance;
        self.memory = Some(memory);
    }
}

pub fn configure<T: Owner>(store: &mut Store<T>) -> Result<(), Error> {
    store.fuel_async_yield_interval(Some(GRANULE))?;
    let cell = store.data().exchange().cell.clone();
    store.fuel_checkpoint(move |left| {
        exchange(&cell, || Turn::Fuel(left)).map(|r| r.map(|(fuel, _)| fuel))
    });
    Ok(())
}

/// # Safety
/// Called directly by an async entry's typed wrapper. Only migratable
/// values may be live on the fiber. The caller must propagate errors.
pub unsafe fn import<T: Owner>(
    mut caller: Caller<'_, T>,
    slot: usize,
    word: u32,
) -> Result<u32, Error> {
    let poll = import_poll(caller.as_context_mut(), slot, word)?;
    // SAFETY: the poll retains no guest borrow or host buffer between turns.
    let (fuel, reply) = unsafe { caller.poll_import(poll)?? };
    caller.set_fuel(fuel)?;
    Ok(reply)
}

/// A distinct dispatch for each allocator phase. Async growth runs between
/// completed dispatches, outside both scoped memory tokens.
pub async fn allocation_turn<T: Owner>(
    mut store: StoreContextMut<'_, T>,
    slot: usize,
    word: u32,
) -> Result<(u32, Memory), Error> {
    let memory = store
        .data()
        .exchange()
        .memory
        .ok_or_else(|| Error::msg("missing entry memory"))?;
    let mut poll = import_poll(store.as_context_mut(), slot, word)?;
    let (fuel, reply) = std::future::poll_fn(|_| poll(store.as_context_mut())).await?;
    store.set_fuel(fuel)?;
    Ok((reply, memory))
}

fn import_poll<T: Owner>(
    store: StoreContextMut<'_, T>,
    slot: usize,
    word: u32,
) -> Result<
    impl FnMut(StoreContextMut<'_, T>) -> Poll<Result<(u64, u32), Error>> + Send + use<T>,
    Error,
> {
    let left = store.get_fuel()?;
    let channel = store.data().exchange();
    let memory = channel
        .memory
        .ok_or_else(|| Error::msg("missing entry memory"))?;
    let cell = channel.cell.clone();
    let invocation = Invocation {
        instance: channel.instance,
        nonce: channel
            .nonce
            .fetch_add(1, Ordering::Relaxed)
            .wrapping_add(1),
    };
    Ok(move |mut store: StoreContextMut<'_, T>| {
        let mut turn = cell
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match std::mem::replace(&mut *turn, Turn::Idle) {
            Turn::Idle => *turn = Turn::Import(left, slot, word, invocation),
            Turn::Access(token, request) => {
                let current = store.data().exchange();
                let valid = token == invocation
                    && token.instance == current.instance
                    && token.nonce == current.nonce.load(Ordering::Relaxed);
                *turn = Turn::Copied(if valid {
                    // SAFETY: the matching synchronous poll pins the complete host range.
                    unsafe { request.apply(memory.data_mut(&mut store)) }
                } else {
                    None
                });
            }
            Turn::Reply(fuel, value) => return Poll::Ready(Ok((fuel, value))),
            _ => return Poll::Ready(Err(Error::msg("entry stopped"))),
        }
        Poll::Pending
    })
}

const INVALID: Stop = Stop::Boundary(b"invalid engine continuation");

enum Phase {
    Ready,
    Polling,
    Parked,
}

/// No memory reference crosses a callback checkpoint. Each access borrows
/// just the selected range for the duration of a checked copy.
pub struct GuestMemory<'a> {
    access: &'a mut dyn FnMut(Access) -> Option<usize>,
}

impl GuestMemory<'_> {
    pub fn size(&mut self) -> Option<usize> {
        (self.access)(Access::Size)
    }

    pub fn read<const N: usize>(&mut self, at: usize) -> Option<[u8; N]> {
        let mut bytes = [0; N];
        (self.access)(Access::Read(at, &mut bytes[..]))?;
        Some(bytes)
    }

    pub fn write(&mut self, at: usize, source: &[u8]) -> Option<()> {
        (self.access)(Access::Write(at, source)).map(|_| ())
    }
}

/// The async block owns the Store by value. Rust drops its awaited operation
/// (including FiberFuture::dispose) before the Store it borrows. On Ready
/// the Store moves to output before leaving the native stack. Charges are
/// last in field order so both exits refund only after engine disposal.
struct Frame<F, T: Owner, R> {
    phase: Phase,
    cell: Cell,
    future: F,
    output: Option<(Store<T>, Option<Result<R, Error>>)>,
    charges: T::Charges,
}

impl<F, T: Owner, R> Frame<F, T, R>
where
    F: Future<Output = (Store<T>, Result<R, Error>)>,
{
    unsafe fn poll(&mut self) -> bool {
        self.phase = Phase::Polling;
        // SAFETY: scoped pins the frame until disposal.
        let future = unsafe { std::pin::Pin::new_unchecked(&mut self.future) };
        match future.poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Pending => {
                self.phase = Phase::Parked;
                false
            }
            Poll::Ready(output) => {
                self.output = Some((output.0, Some(output.1)));
                self.phase = Phase::Ready;
                true
            }
        }
    }
}

impl<F, T: Owner, R> Drop for Frame<F, T, R> {
    fn drop(&mut self) {
        // A native poll returns to its caller even on a peer stop. Never
        // attempt to dispose a running fiber through a second pointer.
        assert!(!matches!(self.phase, Phase::Polling));
        self.phase = Phase::Ready;
        replace(&self.cell, Turn::Idle);
    }
}

struct Entry<'a, H> {
    host: &'a mut H,
    ledger: Ledger,
}

impl<H: Host> Entry<'_, H> {
    fn exhaust(&mut self) -> Stop {
        while let Some(left) = self.host.remaining() {
            // A slice may both lend out our last step and return residuals.
            if let Err(stop) = self.host.debit(left.max(1)) {
                return stop;
            }
        }
        Stop::Engine(Trap::OutOfFuel.into())
    }

    fn settle(&mut self, left: u64, handoff: bool) -> Result<(), Stop> {
        if self.ledger.exhausted(left, handoff) {
            return Err(self.exhaust());
        }
        let due = self.ledger.settle(left, false).ok_or(INVALID)?;
        self.host.debit(due)?;
        self.host.checkpoint()
    }

    // SAFETY: scoped pins the frame and grants exclusive task access until
    // abandonment. Only raw addresses into it may span calls to the host.
    unsafe fn handoff<
        F: Future<Output = (Store<T>, Result<R, Error>)>,
        T: Owner<Charges = H::Charges>,
        R,
    >(
        &mut self,
        frame: *mut Frame<F, T, R>,
    ) -> Result<(), Stop> {
        let request = unsafe { replace(&(*frame).cell, Turn::Idle) };
        let word = match request {
            Turn::Admit(bytes) => {
                let record = self.host.admit(bytes);
                // SAFETY: the engine has no access to the detached charges.
                unsafe {
                    let allowed = record(&mut (*frame).charges);
                    replace(&(*frame).cell, Turn::Reply(0, u32::from(allowed)));
                }
                return Ok(());
            }
            Turn::Fuel(left) => {
                self.settle(left, true)?;
                0
            }
            Turn::Import(left, slot, word, token) => {
                self.settle(left, true)?;
                let poll = self.host.access_poll();
                let mut access = |request| {
                    let mut request = Some(request);
                    let mut result = None;
                    // SAFETY: only this synchronous poll can touch the frame.
                    // It returns Pending inside the import, before any guest instruction.
                    unsafe {
                        poll(&mut || {
                            let frame = &mut *frame;
                            let Some(op) = request.take() else {
                                std::process::abort()
                            };
                            assert!(matches!(frame.phase, Phase::Parked));
                            replace(&frame.cell, Turn::Access(token, op));
                            assert!(!frame.poll());
                            let Turn::Copied(value) = replace(&frame.cell, Turn::Idle) else {
                                std::process::abort()
                            };
                            result = value;
                        });
                    }
                    result
                };
                let value = self.host.dispatch(
                    slot,
                    word,
                    GuestMemory {
                        access: &mut access,
                    },
                );
                // Dispatch settled the callback window even on a request or
                // failure. Check before returning a stop or granting fuel.
                self.host.checkpoint()?;
                value?
            }
            _ => return Err(INVALID),
        };
        let remaining = self.host.remaining();
        if remaining.is_some() != self.ledger.bounded {
            return Err(INVALID);
        }
        let grant = self.ledger.resume(remaining);
        unsafe { replace(&(*frame).cell, Turn::Reply(grant, word)) };
        Ok(())
    }

    fn finish<R>(&mut self, left: u64, outcome: Result<R, Error>) -> Result<R, Stop> {
        match outcome {
            Ok(value) => {
                self.settle(left, false)?;
                Ok(value)
            }
            Err(error) => {
                if crate::load::is_host_memory(&error) {
                    return Err(error.into());
                }
                if self.ledger.exhausted(left, false)
                    || error.downcast_ref::<Trap>() == Some(&Trap::OutOfFuel)
                {
                    return Err(self.exhaust());
                }
                if error.is::<Trap>() {
                    let due = self.ledger.settle(left, true).ok_or(INVALID)?;
                    self.host
                        .debit(due.min(self.host.remaining().unwrap_or(due)))?;
                    self.host.checkpoint()?;
                }
                Err(error.into())
            }
        }
    }
}

/// # Safety
/// Supply a single Wasmtime async operation on a configured exclusive Store.
/// The host must pin the frame, never abandon a native poll, and either
/// return normally or destroy the frame once after dispatch permanently ends.
/// No operation may retain an operand beyond the invocation.
pub unsafe fn drive<T: Owner, R>(
    slot: &mut Option<Store<T>>,
    host: &mut impl Host<Charges = T::Charges>,
    operation: impl AsyncFnOnce(&mut Store<T>) -> Result<R, Error>,
) -> Result<R, Stop> {
    let ledger = Ledger::new(host.remaining());
    let mut store = slot.take().ok_or(INVALID)?;
    store.set_fuel(ledger.armed)?;
    let frame = Frame {
        phase: Phase::Ready,
        cell: store.data().exchange().cell.clone(),
        charges: std::mem::take(store.data_mut().charges()),
        future: async move {
            let result = operation(&mut store).await;
            (store, result)
        },
        output: None::<(Store<T>, Option<Result<R, Error>>)>,
    };
    // SAFETY: no frame borrow crosses a task operation. A peer can publish
    // an end inside poll, but the host leaves only after phase is updated.
    unsafe {
        host.scoped(frame, |host, frame| {
            let mut entry = Entry { host, ledger };
            let mut stop = None;
            loop {
                let ready = entry.host.on_stack(|| (*frame).poll());
                if ready {
                    break;
                }
                if let Some(reason) = stop {
                    return Err(reason);
                }
                if let Err(reason) = entry.handoff(frame) {
                    replace(&(*frame).cell, Turn::Stop);
                    stop = Some(reason);
                }
            }
            // Keep the Store under dispatcher custody across final debits.
            let (store, value) = (*frame).output.as_mut().ok_or(INVALID)?;
            let left = store.get_fuel()?;
            let outcome = value.take().ok_or(INVALID)?;
            let result = match stop {
                Some(reason) => Err(reason),
                None => entry.finish(left, outcome),
            };
            let (mut store, _) = (*frame).output.take().ok_or(INVALID)?;
            *store.data_mut().charges() = std::mem::take(&mut (*frame).charges);
            *slot = Some(store);
            result
        })
    }
}
