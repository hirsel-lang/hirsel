//! The private C ABI a compiled decode component implements behind
//! [`boundary`](super::boundary). The component receives borrowed witness
//! parts, input, limits and the map key, and a host table. Through the table
//! it reserves guest scratch in order (`admit`), takes and returns its own
//! host workspace (`reserve`, `release`) and appends plan blocks in
//! parent-before-child order (`block`). It returns its validator steps and a
//! status. It never sees an address: native code commits the plan.
//!
//! The component may reserve its whole workspace at entry: block copies draw on
//! a separate allowance of the same size, so they never compete with it.
//!
//! The first refusal the host gives poisons the call. Every later `admit`,
//! `reserve` and `block` is refused, and the product is that refusal whatever
//! status the component returns, so a component that drops a refusal cannot
//! commit past it.
use super::boundary::{Admit, Call, Component, Product, Workspace};
use super::witness::Digest;
use hirsel_data::{ErrorKind, ReadFault, image::BlockImage, image::Image};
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

#[repr(C)]
pub struct Host {
    pub state: *mut c_void,
    pub admit: unsafe extern "C" fn(*mut c_void, u64, *mut Capacity) -> u8,
    pub reserve: unsafe extern "C" fn(*mut c_void, u64) -> u8,
    pub release: unsafe extern "C" fn(*mut c_void, u64),
    pub block: unsafe extern "C" fn(*mut c_void, *const NativeBlock) -> u8,
}

/// Return statuses.
pub const SUCCESS: u8 = 0;
pub const HOST_MEMORY: u8 = 1;
pub const CAPACITY: u8 = 2;
/// The component refused the witness after binding (unbound hooks, a plan,
/// ops, rule or site it cannot run): the run stop `DataWitness`.
pub const WITNESS: u8 = 3;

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
pub type Entry = unsafe extern "C" fn(*const NativeCall, *const Host, *mut NativeReturn);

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
    poisoned: Option<ReadFault>,
}

impl State<'_, '_> {
    fn refuse(&mut self, fault: ReadFault) -> u8 {
        self.poisoned.get_or_insert(fault);
        REFUSED
    }
}

/// # Safety
/// `state` is the live [`State`] of the call in progress.
unsafe fn state<'s>(state: *mut c_void) -> &'s mut State<'s, 's> {
    unsafe { &mut *state.cast() }
}

unsafe extern "C" fn admit(s: *mut c_void, n: u64, out: *mut Capacity) -> u8 {
    // SAFETY: the host table lives only for the call that owns `s`.
    let s = unsafe { state(s) };
    if let Some(fault) = &s.poisoned {
        if let ErrorKind::Capacity {
            requested,
            available,
        } = fault.kind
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
        return REFUSED;
    }
    match (s.admit)(n) {
        Ok(()) => OK,
        Err(fault) => {
            if let ErrorKind::Capacity {
                requested,
                available,
            } = fault.kind
                && !out.is_null()
            {
                // SAFETY: as above.
                unsafe {
                    out.write(Capacity {
                        requested,
                        available,
                    })
                };
            }
            s.refuse(fault)
        }
    }
}

unsafe extern "C" fn reserve(s: *mut c_void, n: u64) -> u8 {
    // SAFETY: as `admit`.
    let s = unsafe { state(s) };
    if s.poisoned.is_some() {
        return REFUSED;
    }
    match s.workspace.reserve(n) {
        Ok(()) => OK,
        Err(fault) => s.refuse(fault),
    }
}

unsafe extern "C" fn release(s: *mut c_void, n: u64) {
    // SAFETY: as `admit`.
    unsafe { state(s) }.workspace.release(n);
}

unsafe extern "C" fn block(s: *mut c_void, b: *const NativeBlock) -> u8 {
    // SAFETY: as `admit`.
    let s = unsafe { state(s) };
    if s.poisoned.is_some() {
        return REFUSED;
    }
    // SAFETY: the component passes a live block whose bytes it borrows for
    // this call only; they are copied before it returns.
    let b = unsafe { &*b };
    // The copy is host memory held until commit: it draws on its own allowance.
    if let Err(fault) = s.copies.reserve(b.bytes.len) {
        return s.refuse(fault);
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

    fn run(&mut self, call: Call<'_>, admit_fn: &mut Admit<'_>) -> Product {
        let l = call.limits;
        let native = NativeCall {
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
        let mut s = State {
            admit: admit_fn,
            workspace: call.workspace,
            copies: Workspace::for_limits(&l),
            blocks: Vec::new(),
            poisoned: None,
        };
        let host = Host {
            state: (&raw mut s).cast(),
            admit,
            reserve,
            release,
            block,
        };
        let mut ret = NativeReturn::default();
        // SAFETY: every pointer in `native` and `host` outlives the call, and
        // the entry is the linked component's exported ABI entry.
        unsafe { (self.entry)(&native, &host, &mut ret) };
        let result = match (s.poisoned, ret.status) {
            (Some(fault), _) => Err(fault),
            (None, SUCCESS) => Ok(Image { blocks: s.blocks }),
            (None, HOST_MEMORY) => Err(ReadFault::resource(ErrorKind::HostMemory)),
            (None, CAPACITY) => Err(ReadFault::resource(ErrorKind::Capacity {
                requested: ret.capacity.requested,
                available: ret.capacity.available,
            })),
            (None, WITNESS) => Err(ReadFault::resource(ErrorKind::Invalid(
                "data_decode witness",
            ))),
            (None, _) => Err(ReadFault::resource(ErrorKind::Invalid(
                "data_decode component status",
            ))),
        };
        Product {
            validator_steps: ret.validator_steps,
            result,
        }
    }
}
