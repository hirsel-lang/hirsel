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
//! fault, never undefined behaviour.
use super::boundary::{Admit, Call, Component, Failure, Product, Refused, Workspace};
use super::witness::Digest;
use hirsel_data::image::{BlockImage, Image};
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
/// SHA-256 of `witness.TABLE` (closed ops v1) in
/// `compiler/hirsel-guest-eval/witness.hirsel`, as the compiler seals it.
pub const COMPONENT: Digest = [
    0x2e, 0x9f, 0x21, 0x6a, 0xad, 0x54, 0xd2, 0x0d, 0x37, 0xa2, 0x5d, 0xbc, 0x30, 0x06, 0xfb, 0x98,
    0x2c, 0xc2, 0xac, 0x1c, 0xd1, 0xda, 0x06, 0x1b, 0x64, 0x92, 0x11, 0xe2, 0x21, 0x75, 0xcc, 0x54,
];

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct NativeReturn {
    pub status: u8,
    pub validator_steps: u64,
    /// The refusal a [`CAPACITY`] status reports.
    pub capacity: Capacity,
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
    let bytes = if b.bytes.len == 0 {
        Vec::new()
    } else {
        // SAFETY: `len` initialized bytes at `data`, per the ABI.
        unsafe { std::slice::from_raw_parts(b.bytes.data, b.bytes.len as usize) }.to_vec()
    };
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
