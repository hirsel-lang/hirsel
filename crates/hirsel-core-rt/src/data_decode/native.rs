//! The private C ABI `data_decode/1` a compiled decode component implements
//! behind [`boundary`](super::boundary). The component exports one entry,
//! [`SYMBOL`], which receives borrowed witness parts, input, limits, the map
//! key and an opaque per-call `state`. It calls back into nothing: it imports
//! exactly four fixed core-rt providers, each taking that `state`:
//!
//! - [`hirsel_data_decode_admit`] reserves guest scratch, in call order;
//! - [`hirsel_data_decode_alloc`] and [`hirsel_data_decode_free`] take and
//!   return its own implementation memory, charged to the host workspace;
//! - [`hirsel_data_decode_block`] appends a plan block in parent-before-child
//!   order, copied before it returns.
//!
//! It returns its validator steps and a status. It never sees an address:
//! native code commits the plan. All mutable state lives in the call's
//! `State`; dropping it frees every allocation the component left.
//!
//! The component may allocate its whole workspace at entry: block copies draw
//! on a separate allowance of the same size, so they never compete with it.
//!
//! The first refusal the host gives poisons the call. Every later `admit`,
//! `alloc` and `block` is refused, and the product is that refusal whatever
//! status the component returns, so a component that drops a refusal cannot
//! commit past it. A `free` the call's ledger does not match is a component
//! fault, never undefined behaviour. Every host allocation the providers make
//! is fallible: an exhausted host allocator is [`HOST_MEMORY`], never an abort.
//!
//! The entry runs on the task's own stack. Before entering it the host proves
//! [`STACK_ROOM`] of writable, guarded stack below its call, or refuses the
//! decode with the run stop `Stack` without entering it.
use super::boundary::{Admit, Call, Component, Failure, Product, Refused, Workspace};
use super::witness::Digest;
use hirsel_data::image::{BlockImage, Image};
use hirsel_rt_kernel::{stack_guard::StackKind, worker_fault};
use std::alloc::Layout;
use std::collections::HashMap;
use std::ffi::c_void;

/// A borrowed byte range. `data` may dangle when `len` is zero.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Bytes {
    pub data: *const u8,
    pub len: u64,
}

impl Bytes {
    fn of(bytes: &[u8]) -> Self {
        Self {
            data: bytes.as_ptr(),
            len: bytes.len() as u64,
        }
    }
}

/// One private call. `limits` is the FORM call's nine limit words in order.
#[repr(C)]
pub struct NativeCall {
    /// The call's state: the first argument of every provider.
    pub state: *mut c_void,
    pub plan: Bytes,
    pub ops: Bytes,
    pub input: Bytes,
    pub limits: [u64; 9],
    /// The prepared map key lanes the decoded maps hash with.
    pub key: [u64; 4],
    /// 1 when the witness's validator operations run.
    pub execute: u8,
}

/// One plan block. `parent` is [`ROOT`] for block 0 and an earlier block's
/// index otherwise; `offset` is the pointer slot in that parent.
#[repr(C)]
pub struct NativeBlock {
    pub bytes: Bytes,
    pub align: u64,
    pub charge: u64,
    pub graph: u8,
    pub parent: u64,
    pub offset: u64,
}

/// The `parent` of the root block.
pub const ROOT: u64 = u64::MAX;

/// Host answers: [`OK`] or [`REFUSED`].
pub const OK: u8 = 0;
pub const REFUSED: u8 = 1;

/// `admit` fills this on [`REFUSED`] with the guest's capacity refusal.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Capacity {
    pub requested: u64,
    pub available: u64,
}

/// Return statuses.
pub const SUCCESS: u8 = 0;
pub const HOST_MEMORY: u8 = 1;
pub const CAPACITY: u8 = 2;
/// The component refused the witness after binding (unbound hooks, a plan,
/// ops, rule or site it cannot run): the run stop `DataWitness`. Only witness
/// causes return it; a rule's `ValidatorFault` is a report under [`SUCCESS`].
pub const WITNESS: u8 = 3;
/// The component trapped or broke an invariant. Any status outside this list
/// is treated the same: the run stop `Code`.
pub const FAULT: u8 = 4;

/// The ABI revision the entry and providers carry.
pub const ABI: &str = "data_decode/1";
/// The symbol the compiled `hirsel.ai/guest_eval` component exports.
pub const SYMBOL: &str = "hirsel_data_decode_component";
/// SHA-256 of `witness.TABLE` (closed ops v4, bound to the `data_decode/1`
/// ABI) in `compiler/hirsel-guest-eval/witness.hirsel`, as the compiler seals it.
pub const COMPONENT: Digest = [
    0xe2, 0x24, 0x3e, 0x4d, 0xbf, 0x0f, 0xf5, 0x6c, 0xcf, 0x1b, 0xd2, 0xea, 0x57, 0xaa, 0xea, 0x61,
    0xbe, 0x35, 0xe6, 0xbb, 0x51, 0xe4, 0x39, 0x44, 0xaa, 0x40, 0x95, 0xfe, 0xa3, 0x6b, 0x2b, 0x81,
];

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct NativeReturn {
    pub status: u8,
    pub validator_steps: u64,
    /// The refusal a [`CAPACITY`] status reports.
    pub capacity: Capacity,
}

/// The stack the entry needs below the host's call into it: its checked
/// budget, two frames past the check and the providers' own calls.
pub const STACK_ROOM: usize = hirsel_core_layout::component::STACK_ROOM as usize;

/// Prove `bytes` of writable stack below this frame on a guarded stack. An
/// unguarded stack (no worker slot, no current task) has no bound to check,
/// so it is refused too: [`worker_fault::room`] alone would pass it.
pub(super) fn preflight(bytes: usize) -> Result<(), Failure> {
    let guarded = worker_fault::current_slot().is_some_and(|slot| {
        let (_, guard_end, _, kind) = slot.bounds();
        kind != StackKind::None && guard_end != 0
    });
    if !guarded {
        return Err(Failure::Refused(Refused::Stack));
    }
    worker_fault::room(bytes).map_err(|stop| {
        Failure::Refused(if stop.name() == "HostMemory" {
            Refused::HostMemory
        } else {
            Refused::Stack
        })
    })
}

/// The component's exported entry.
pub type Entry = unsafe extern "C" fn(*const NativeCall, *mut NativeReturn);

/// A linked compiled component: its closed identity and its entry.
pub struct Native {
    pub digest: Digest,
    pub entry: Entry,
}

struct State<'c, 'a> {
    admit: &'c mut Admit<'a>,
    workspace: &'c mut Workspace,
    copies: Workspace,
    blocks: Vec<BlockImage>,
    /// Live implementation allocations: address to layout.
    held: HashMap<usize, Layout>,
    poisoned: Option<Failure>,
}

impl State<'_, '_> {
    fn refuse(&mut self, failure: Failure) -> u8 {
        self.poisoned.get_or_insert(failure);
        REFUSED
    }
}

impl Drop for State<'_, '_> {
    fn drop(&mut self) {
        for (p, layout) in self.held.drain() {
            // SAFETY: the ledger holds exactly the live blocks `alloc` returned.
            unsafe { std::alloc::dealloc(p as *mut u8, layout) };
            self.workspace.release(layout.size() as u64);
        }
    }
}

/// # Safety
/// `state` is the live [`State`] of the call in progress.
unsafe fn state<'s>(state: *mut c_void) -> &'s mut State<'s, 's> {
    unsafe { &mut *state.cast() }
}

fn write_capacity(out: *mut Capacity, failure: Failure) {
    if let Failure::Refused(Refused::Capacity {
        requested,
        available,
    }) = failure
        && !out.is_null()
    {
        // SAFETY: the component passes a writable `Capacity` or null.
        unsafe {
            out.write(Capacity {
                requested,
                available,
            })
        };
    }
}

/// Admit `n` guest scratch bytes. On [`REFUSED`] `out` (when not null) holds
/// the guest's capacity refusal.
///
/// # Safety
/// `s` is the `state` of the call in progress; `out` is null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_data_decode_admit(
    s: *mut c_void,
    n: u64,
    out: *mut Capacity,
) -> u8 {
    // SAFETY: as this provider's contract.
    let s = unsafe { state(s) };
    if let Some(failure) = s.poisoned {
        write_capacity(out, failure);
        return REFUSED;
    }
    match (s.admit)(n) {
        Ok(()) => OK,
        Err(fault) => {
            let failure = Failure::from(fault);
            write_capacity(out, failure);
            s.refuse(failure)
        }
    }
}

/// Allocate `n` bytes at `align` (a power of two) from the host workspace.
///
/// # Safety
/// `s` is the `state` of the call in progress; `out` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_data_decode_alloc(
    s: *mut c_void,
    n: u64,
    align: u64,
    out: *mut *mut u8,
) -> u8 {
    // SAFETY: as this provider's contract.
    let s = unsafe { state(s) };
    if s.poisoned.is_some() {
        return REFUSED;
    }
    if out.is_null() || !align.is_power_of_two() {
        return s.refuse(Failure::Fault);
    }
    // Charged before use. A zero-size block still takes one byte, so every
    // allocation has a distinct address.
    let size = n.max(1);
    if s.workspace.reserve(size).is_err() {
        return s.refuse(Failure::Refused(Refused::HostMemory));
    }
    let layout = usize::try_from(size)
        .ok()
        .zip(usize::try_from(align).ok())
        .and_then(|(size, align)| Layout::from_size_align(size, align).ok());
    // SAFETY: the layout has a non-zero size.
    let p = layout.map_or(std::ptr::null_mut(), |l| unsafe { std::alloc::alloc(l) });
    let Some(layout) = layout.filter(|_| !p.is_null()) else {
        s.workspace.release(size);
        return s.refuse(Failure::Refused(Refused::HostMemory));
    };
    if s.held.try_reserve(1).is_err() {
        // SAFETY: `p` was just allocated at `layout` and never handed out.
        unsafe { std::alloc::dealloc(p, layout) };
        s.workspace.release(size);
        return s.refuse(Failure::Refused(Refused::HostMemory));
    }
    s.held.insert(p as usize, layout);
    // SAFETY: as this provider's contract.
    unsafe { out.write(p) };
    OK
}

/// Return a block `alloc` gave this call, with the size and alignment it was
/// taken at. Any other address, size or alignment is a component fault. A
/// poisoned call still returns its blocks.
///
/// # Safety
/// `s` is the `state` of the call in progress.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_data_decode_free(s: *mut c_void, p: *mut u8, n: u64, align: u64) {
    // SAFETY: as this provider's contract.
    let s = unsafe { state(s) };
    let matches = s
        .held
        .get(&(p as usize))
        .is_some_and(|l| l.size() as u64 == n.max(1) && l.align() as u64 == align);
    if !matches {
        s.poisoned.get_or_insert(Failure::Fault);
        return;
    }
    #[expect(clippy::unwrap_used, reason = "matched above")]
    let layout = s.held.remove(&(p as usize)).unwrap();
    // SAFETY: `p` is a live block this call allocated at `layout`.
    unsafe { std::alloc::dealloc(p, layout) };
    s.workspace.release(layout.size() as u64);
}

/// Append one plan block, copying its bytes before returning.
///
/// # Safety
/// `s` is the `state` of the call in progress; `b` is a live block whose
/// `len` bytes at `data` are initialized.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_data_decode_block(s: *mut c_void, b: *const NativeBlock) -> u8 {
    // SAFETY: as this provider's contract.
    let s = unsafe { state(s) };
    if s.poisoned.is_some() {
        return REFUSED;
    }
    if b.is_null() {
        return s.refuse(Failure::Fault);
    }
    // SAFETY: as this provider's contract.
    let b = unsafe { &*b };
    // The copy is host memory held until commit: it draws on its own allowance.
    if s.copies.reserve(b.bytes.len).is_err() {
        return s.refuse(Failure::Refused(Refused::HostMemory));
    }
    let mut bytes = Vec::new();
    let len = usize::try_from(b.bytes.len).unwrap_or(usize::MAX);
    if bytes.try_reserve_exact(len).is_err() || s.blocks.try_reserve(1).is_err() {
        s.copies.release(b.bytes.len);
        return s.refuse(Failure::Refused(Refused::HostMemory));
    }
    if len != 0 {
        // SAFETY: `len` initialized bytes at `data`, per the ABI; `bytes` has
        // room for them.
        bytes.extend_from_slice(unsafe { std::slice::from_raw_parts(b.bytes.data, len) });
    }
    let index = |n: u64| usize::try_from(n).unwrap_or(usize::MAX);
    s.blocks.push(BlockImage {
        bytes,
        align: b.align,
        charge: b.charge,
        graph: b.graph != 0,
        parent: (b.parent != ROOT).then(|| (index(b.parent), index(b.offset))),
        address: 0,
    });
    OK
}

impl Component for Native {
    fn digest(&self) -> Digest {
        self.digest
    }

    fn run(&mut self, call: Call<'_>, admit: &mut Admit<'_>) -> Product {
        if let Err(failure) = preflight(STACK_ROOM) {
            return Product {
                validator_steps: 0,
                result: Err(failure),
            };
        }
        let l = call.limits;
        let mut s = State {
            admit,
            workspace: call.workspace,
            copies: Workspace::for_limits(&l),
            blocks: Vec::new(),
            held: HashMap::new(),
            poisoned: None,
        };
        let native = NativeCall {
            state: (&raw mut s).cast(),
            plan: Bytes::of(call.witness.plan),
            ops: Bytes::of(call.witness.ops),
            input: Bytes::of(call.input),
            limits: [
                l.input_bytes as u64,
                l.depth as u64,
                l.nodes as u64,
                l.collection as u64,
                l.decoded_bytes as u64,
                l.comparison_bytes as u64,
                l.diagnostics as u64,
                l.validation_steps,
                l.validation_bytes,
            ],
            key: call.key.words(),
            execute: u8::from(call.execute),
        };
        let mut ret = NativeReturn::default();
        // SAFETY: every pointer in `native` outlives the call, and the entry
        // is the linked component's exported ABI entry.
        unsafe { (self.entry)(&native, &mut ret) };
        let result = match (s.poisoned, ret.status) {
            (Some(failure), _) => Err(failure),
            (None, SUCCESS) => Ok(Image {
                blocks: std::mem::take(&mut s.blocks),
            }),
            (None, HOST_MEMORY) => Err(Failure::Refused(Refused::HostMemory)),
            (None, CAPACITY) => Err(Failure::Refused(Refused::Capacity {
                requested: ret.capacity.requested,
                available: ret.capacity.available,
            })),
            (None, WITNESS) => Err(Failure::Witness),
            (None, _) => Err(Failure::Fault),
        };
        Product {
            validator_steps: ret.validator_steps,
            result,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unguarded_stack_is_refused_before_entry_whatever_room_it_has() {
        // A plain test thread has no worker slot and no task: room() alone
        // passes it, so only the guard check stands between it and the entry.
        assert_eq!(worker_fault::room(STACK_ROOM).map_err(|_| ()), Ok(()));
        assert_eq!(preflight(0), Err(Failure::Refused(Refused::Stack)));
        assert_eq!(preflight(STACK_ROOM), Err(Failure::Refused(Refused::Stack)));
    }

    #[test]
    fn a_copy_the_host_cannot_hold_is_refused_as_host_memory_without_aborting() {
        let mut admit = |_: u64| Ok(());
        let mut workspace = Workspace::new(u64::MAX);
        let mut s = State {
            admit: &mut admit,
            workspace: &mut workspace,
            copies: Workspace::new(u64::MAX),
            blocks: Vec::new(),
            held: HashMap::new(),
            poisoned: None,
        };
        let state: *mut c_void = (&raw mut s).cast();
        // Within both allowances, but past `isize::MAX`: no host allocation
        // can hold it, and an infallible copy would abort on capacity
        // overflow. It is never read, so `data` may dangle.
        let huge = 1u64 << 63;
        let b = NativeBlock {
            bytes: Bytes {
                data: std::ptr::NonNull::<u8>::dangling().as_ptr(),
                len: huge,
            },
            align: 8,
            charge: huge,
            graph: 0,
            parent: ROOT,
            offset: 0,
        };
        // SAFETY: `state` is the live call state; `b` is a live block.
        assert_eq!(unsafe { hirsel_data_decode_block(state, &b) }, REFUSED);
        assert_eq!(s.poisoned, Some(Failure::Refused(Refused::HostMemory)));
        assert!(s.blocks.is_empty());
        // The refused copy's allowance came back whole.
        assert_eq!(s.copies.reserve(u64::MAX).map_err(|_| ()), Ok(()));
        // The workspace path refuses the same way and keeps its ledger empty.
        s.poisoned = None;
        let mut p = std::ptr::null_mut();
        // SAFETY: as above; `p` is writable.
        assert_eq!(
            unsafe { hirsel_data_decode_alloc(state, huge, 8, &mut p) },
            REFUSED
        );
        assert_eq!(s.poisoned, Some(Failure::Refused(Refused::HostMemory)));
        assert!(s.held.is_empty());
    }
}
