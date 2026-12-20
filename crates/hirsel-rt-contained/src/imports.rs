//! FFI-15: a contained module's v4 descriptor and its import table. Each row
//! is bound into the module's own linker with its exact scalar signature. A
//! guest call parks the engine fiber with its lanes in the store's words; the
//! task then calls the row's reverse wrapper with a token for the scoped guest
//! memory. Only a requesting row can end the entry with a normal request.
use super::{State, canonical_f32, canonical_f64};
use hirsel_core_contained::continuation::{self, GuestMemory, Stop as End};
use hirsel_core_contained::wasmtime::{
    AsContextMut, Caller, Error, FuncType, Linker, Val, ValRaw, ValType,
};
use hirsel_core_layout::abi_layout::{self as abi, contained_v4 as v4, contained_v4::Lane};
use hirsel_rt_kernel::{Context, foreign::contained::Module};
use std::{
    ffi::c_void,
    mem::MaybeUninit,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

/// One contained module (FFI-15): the kernel's module record, then its
/// import table, in binary order. The table address is null when it is empty.
#[repr(C)]
pub(crate) struct ModuleV4 {
    pub(super) base: Module,
    imports: *const Row,
    import_count: usize,
    pub(super) mode: u8,
    pub(super) reserved: [u8; 7],
    memory: *const u8,
    memory_len: usize,
    initialize: *const u8,
    initialize_len: usize,
}

/// The reverse wrapper `(ctx, state, memory_token, words, out, site) -> u8`.
/// It writes a non-unit reply or a canonical request word to `out`.
/// The opaque token is valid only for this wrapper call.
pub(crate) type Wrapper =
    unsafe extern "C" fn(*mut Context, *mut c_void, *mut c_void, *mut u64, *mut u64, u64) -> u8;

#[repr(C)]
pub(crate) struct Row {
    namespace: *const u8,
    namespace_len: usize,
    field: *const u8,
    field_len: usize,
    lanes: *const u8,
    param_count: usize,
    result: u8,
    requesting: u8,
    reserved: [u8; 6],
    pub(super) invoke: Wrapper,
}

const _: () = {
    use std::mem::offset_of;
    assert!(size_of::<ModuleV4>() == v4::MODULE_BYTES);
    assert!(abi::CONTAINED_MODULE_ARTIFACT == v4::MODULE_ARTIFACT);
    assert!(abi::CONTAINED_MODULE_LEN == v4::MODULE_LEN);
    assert!(abi::CONTAINED_MODULE_LOAN_AREA == v4::MODULE_LOAN_AREA);
    assert!(abi::CONTAINED_MODULE_LOAN_AREA_LEN == v4::MODULE_LOAN_AREA_LEN);
    assert!(abi::CONTAINED_MODULE_OPERATIONS == v4::MODULE_OPERATIONS);
    assert!(offset_of!(ModuleV4, base) == 0);
    assert!(offset_of!(ModuleV4, imports) == v4::MODULE_IMPORTS as usize);
    assert!(offset_of!(ModuleV4, import_count) == v4::MODULE_IMPORT_COUNT);
    assert!(offset_of!(ModuleV4, mode) == v4::MODULE_MODE);
    assert!(offset_of!(ModuleV4, reserved) == v4::MODULE_RESERVED);
    assert!(offset_of!(ModuleV4, memory) == v4::MODULE_MEMORY as usize);
    assert!(offset_of!(ModuleV4, memory_len) == v4::MODULE_MEMORY_LEN);
    assert!(offset_of!(ModuleV4, initialize) == v4::MODULE_INITIALIZE as usize);
    assert!(offset_of!(ModuleV4, initialize_len) == v4::MODULE_INITIALIZE_LEN);
    assert!(size_of::<super::InstanceKey>() == v4::INSTANCE_BYTES);
    assert!(offset_of!(super::InstanceKey, id) == v4::INSTANCE_ID);
    assert!(offset_of!(super::InstanceKey, generation) == v4::INSTANCE_GENERATION);
    assert!(abi::CONTAINED_CALL_BYTES == v4::CALL_BYTES);
    assert!(abi::CONTAINED_CALL_MODULE == v4::CALL_MODULE);
    assert!(abi::CONTAINED_CALL_NAME == v4::CALL_NAME);
    assert!(abi::CONTAINED_CALL_NAME_LEN == v4::CALL_NAME_LEN);
    assert!(abi::CONTAINED_CALL_PARAMETERS == v4::CALL_PARAMETERS);
    assert!(abi::CONTAINED_CALL_TYPES == v4::CALL_TYPES);
    assert!(abi::CONTAINED_CALL_COUNT == v4::CALL_COUNT);
    assert!(abi::CONTAINED_CALL_NEW == v4::CALL_NEW);
    assert!(abi::CONTAINED_CALL_RESULT == v4::CALL_RESULT);
    assert!(abi::CONTAINED_CALL_RELEASE == v4::CALL_RELEASE);
    assert!(size_of::<Row>() == v4::IMPORT_ROW_BYTES);
    assert!(offset_of!(Row, namespace) == v4::IMPORT_MOD_PTR as usize);
    assert!(offset_of!(Row, namespace_len) == v4::IMPORT_MOD_LEN);
    assert!(offset_of!(Row, field) == v4::IMPORT_FIELD_PTR as usize);
    assert!(offset_of!(Row, field_len) == v4::IMPORT_FIELD_LEN);
    assert!(offset_of!(Row, lanes) == v4::IMPORT_LANES_PTR as usize);
    assert!(offset_of!(Row, param_count) == v4::IMPORT_PARAM_COUNT);
    assert!(offset_of!(Row, result) == v4::IMPORT_RESULT_TAG);
    assert!(offset_of!(Row, requesting) == v4::IMPORT_REQUESTING);
    assert!(offset_of!(Row, reserved) == v4::IMPORT_RESERVED);
    assert!(offset_of!(Row, invoke) == v4::IMPORT_FN_PTR as usize);
};

/// # Safety
/// `len` bytes at `data` are static whenever `len` is nonzero.
unsafe fn bytes(data: *const u8, len: usize) -> &'static [u8] {
    if len == 0 {
        &[]
    } else {
        // SAFETY: as above.
        unsafe { std::slice::from_raw_parts(data, len) }
    }
}

impl ModuleV4 {
    /// # Safety
    /// The image pins both admitted names.
    #[expect(
        clippy::disallowed_methods,
        reason = "the descriptor's export names are compiler-emitted static UTF-8 names"
    )]
    pub(super) unsafe fn names(&self) -> (&'static str, &'static str) {
        // SAFETY: the compiler emits static UTF-8 names.
        unsafe {
            (
                std::str::from_utf8_unchecked(bytes(self.memory, self.memory_len)),
                std::str::from_utf8_unchecked(bytes(self.initialize, self.initialize_len)),
            )
        }
    }

    pub(super) fn rows(&self) -> &'static [Row] {
        if self.import_count == 0 {
            &[]
        } else {
            // SAFETY: the linker placed `import_count` static rows here.
            unsafe { std::slice::from_raw_parts(self.imports, self.import_count) }
        }
    }
}

#[derive(PartialEq, Eq, Hash)]
pub(super) struct Binding {
    namespace: &'static [u8],
    field: &'static [u8],
    lanes: &'static [u8],
    result: u8,
    requesting: u8,
}

impl Row {
    pub(super) fn is_allocator(&self) -> bool {
        let row = self.binding();
        self.reserved == [0; 6]
            && row.requesting == 0
            && row.lanes == [v4::LANE_U32]
            && row.result == v4::LANE_U32
    }

    pub(super) fn binding(&self) -> Binding {
        // SAFETY: the checked descriptor names static strings and lane tags.
        unsafe {
            Binding {
                namespace: bytes(self.namespace, self.namespace_len),
                field: bytes(self.field, self.field_len),
                lanes: bytes(self.lanes, self.param_count),
                result: self.result,
                requesting: self.requesting,
            }
        }
    }

    fn text(data: *const u8, len: usize) -> Result<&'static str, Error> {
        // SAFETY: the row's names are static.
        std::str::from_utf8(unsafe { bytes(data, len) })
            .map_err(|_| Error::msg("contained import name"))
    }

    fn lanes(&self) -> Result<(Vec<Lane>, Option<Lane>), Error> {
        let lane = |tag| Lane::from_tag(tag).ok_or_else(|| Error::msg("contained import lane"));
        // SAFETY: the row's lane tags are static.
        let params = unsafe { bytes(self.lanes, self.param_count) };
        let params = params
            .iter()
            .map(|&tag| lane(tag))
            .collect::<Result<_, _>>()?;
        let result = match self.result {
            v4::RESULT_UNIT => None,
            tag => Some(lane(tag)?),
        };
        Ok((params, result))
    }
}

/// The words of the crossing in flight: each lane in order, then the result
/// in the last word. The store and its entry's crossing share them, and the
/// engine rendezvous orders every access.
pub(crate) type Words = Arc<[AtomicU64]>;

pub(crate) fn words(rows: &[Row]) -> Words {
    let lanes = rows.iter().map(|row| row.param_count).max().unwrap_or(0);
    (0..=lanes).map(|_| AtomicU64::new(0)).collect()
}

fn core(lane: Lane) -> ValType {
    match lane {
        Lane::I32 | Lane::U32 => ValType::I32,
        Lane::I64 | Lane::U64 => ValType::I64,
        Lane::F32 => ValType::F32,
        Lane::F64 => ValType::F64,
    }
}

pub(crate) fn bind(
    linker: &mut Linker<State>,
    rows: &'static [Row],
    allocator: Option<u32>,
) -> Result<(), Error> {
    for (slot, row) in rows.iter().enumerate() {
        let (params, result) = row.lanes()?;
        let ty = FuncType::new(
            linker.engine(),
            params.iter().map(|&lane| core(lane)),
            result.map(core),
        );
        let namespace = Row::text(row.namespace, row.namespace_len)?;
        let field = Row::text(row.field, row.field_len)?;
        if allocator == Some(slot as u32) {
            linker.func_new_async(namespace, field, ty, move |mut caller, params, out| {
                Box::new(async move {
                    let [Val::I32(n)] = params else {
                        return Err(Error::msg("invalid allocation request"));
                    };
                    let offset =
                        super::allocator::allocate(caller.as_context_mut(), slot, *n as u32, false)
                            .await?;
                    out[0] = Val::I32(offset as i32);
                    Ok(())
                })
            })?;
            continue;
        }
        // SAFETY: `cross` reads exactly the row's lanes and writes its result,
        // which match `ty`.
        unsafe {
            linker.func_new_unchecked(namespace, field, ty, move |caller, raw| {
                cross(caller, slot, &params, result, raw)
            })
        }?;
    }
    Ok(())
}

fn cross(
    caller: Caller<'_, State>,
    slot: usize,
    params: &[Lane],
    result: Option<Lane>,
    raw: &mut [MaybeUninit<ValRaw>],
) -> Result<(), Error> {
    // The store owns the words for as long as this fiber can run, and only
    // raw addresses stay live across the park.
    let words: *const [AtomicU64] = Arc::as_ptr(&caller.data().words);
    {
        // SAFETY: as above; the guest's arguments are initialized.
        let words = unsafe { &*words };
        for ((lane, value), word) in params.iter().zip(raw.iter()).zip(words) {
            let value = unsafe { value.assume_init_ref() };
            word.store(
                match lane {
                    Lane::I32 | Lane::U32 => u64::from(value.get_u32()),
                    Lane::I64 | Lane::U64 => value.get_u64(),
                    Lane::F32 => u64::from(canonical_f32(value.get_f32())),
                    Lane::F64 => canonical_f64(value.get_f64()),
                },
                Ordering::Relaxed,
            );
        }
    }
    // SAFETY: this frame keeps only scalars and raw addresses live on the fiber.
    unsafe { continuation::import(caller, slot, 0) }?;
    if let Some(lane) = result {
        // SAFETY: as above.
        let words = unsafe { &*words };
        let bits = words
            .last()
            .ok_or_else(|| Error::msg("contained import words"))?
            .load(Ordering::Relaxed);
        let value = match lane {
            Lane::I32 | Lane::U32 => ValRaw::i32(bits as u32 as i32),
            Lane::I64 | Lane::U64 => ValRaw::i64(bits as i64),
            Lane::F32 => ValRaw::f32(canonical_f32(bits as u32)),
            Lane::F64 => ValRaw::f64(canonical_f64(bits)),
        };
        raw.first_mut()
            .ok_or_else(|| Error::msg("contained import result"))?
            .write(value);
    }
    Ok(())
}

pub(crate) struct Crossing {
    pub(super) rows: &'static [Row],
    pub(super) words: Words,
    pub(super) state: *mut c_void,
    pub(super) site: u64,
}

impl Crossing {
    /// Call row `slot`'s reverse wrapper. A completed call leaves its result
    /// in the last word. A failure never reads that word. A request can
    /// carry only a canonical RequestedExit or RequestedTrap.
    ///
    /// # Safety
    /// The current task owns `context` and the engine is parked on `slot`.
    pub(super) unsafe fn run(
        &self,
        context: *mut Context,
        slot: usize,
        mut memory: GuestMemory<'_>,
    ) -> Result<u32, End> {
        let Some(row) = self.rows.get(slot) else {
            return Err(End::Boundary(b"contained trap: host import"));
        };
        if row.requesting > 1 || row.reserved != [0; 6] {
            return Err(End::Boundary(b"invalid contained import row"));
        }
        // SAFETY: the parked guest lends its words exclusively. No borrow
        // of the cause chain or the task spans the wrapper.
        unsafe {
            let prior = (*context).causes.tail_ptr();
            let words = self.words.as_ptr().cast_mut().cast::<u64>();
            let out = words.add(self.words.len() - 1);
            // An omitted request word must never reuse an earlier reply.
            if row.requesting != 0 {
                out.write(u64::MAX);
            }
            let status = super::guest::scoped(context, &mut memory, |token| {
                (row.invoke)(context, self.state, token, words, out, self.site)
            });
            if (*context).causes.tail_ptr() != prior {
                return Err(End::Recorded);
            }
            match status? {
                v4::OK => Ok(0),
                v4::TYPED_BOUNDARY_STOP if row.requesting == 1 => {
                    match v4::decode_stop(out.read()) {
                        Some((v4::REQUESTED_EXIT, code)) => Err(End::RequestExit(code)),
                        Some((v4::REQUESTED_TRAP, 0)) => Err(End::RequestTrap),
                        _ => Err(End::Boundary(b"invalid contained import request")),
                    }
                }
                _ => Err(End::Boundary(b"contained trap: host import failed")),
            }
        }
    }
}

pub(crate) fn invoke(
    crossing: &Crossing,
) -> impl FnMut(*mut Context, usize, u32, GuestMemory<'_>) -> Result<u32, End> + '_ {
    // SAFETY: the driver dispatches on the task with the engine parked.
    move |context, slot, _, memory| unsafe { crossing.run(context, slot, memory) }
}

#[cfg(test)]
#[path = "imports_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "lifecycle.rs"]
mod lifecycle;
