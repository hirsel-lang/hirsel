//! Stable cause slots and prepaid storage for bounded unwrap diagnostics.
use super::*;

pub(super) type DisplayBytes = [u8; hirsel_core_layout::show::DETAIL_BYTES];
type Cells = crate::slot_pool::SlotPool<Cell, DisplayBytes>;
static CELLS: Cells = Cells::new();

const CELL_CACHE_CAP: usize = 16;
const CELL_CACHE_BATCH: usize = 8;

/// Bounded per-thread free cache of uninitialized `Cell` slots, avoiding global
/// `CELLS` mutex contention across workers on resource creation/finalization.
struct CellCache {
    len: usize,
    slots: [MaybeUninit<NonNull<MaybeUninit<Cell>>>; CELL_CACHE_CAP],
}

impl CellCache {
    const fn new() -> Self {
        Self {
            len: 0,
            slots: [const { MaybeUninit::uninit() }; CELL_CACHE_CAP],
        }
    }

    fn pop(&mut self) -> NonNull<MaybeUninit<Cell>> {
        if self.len == 0 {
            CELLS.reserve_batch(&mut self.slots[..CELL_CACHE_BATCH]);
            self.len = CELL_CACHE_BATCH;
        }
        self.len -= 1;
        // SAFETY: `slots[..self.len + 1]` are initialized live reservations.
        unsafe { self.slots[self.len].assume_init() }
    }

    unsafe fn push(&mut self, slot: NonNull<MaybeUninit<Cell>>) {
        if self.len == CELL_CACHE_CAP {
            let keep = CELL_CACHE_CAP - CELL_CACHE_BATCH;
            // SAFETY: `slots[keep..CELL_CACHE_CAP]` are initialized unowned slots.
            let flush = unsafe {
                std::slice::from_raw_parts(
                    self.slots
                        .as_ptr()
                        .add(keep)
                        .cast::<NonNull<MaybeUninit<Cell>>>(),
                    CELL_CACHE_BATCH,
                )
            };
            self.len = keep;
            // SAFETY: forwarded caller contract for every flushed slot.
            unsafe { CELLS.release_batch(flush) };
        }
        self.slots[self.len].write(slot);
        self.len += 1;
    }
}

impl Drop for CellCache {
    fn drop(&mut self) {
        if self.len != 0 {
            // SAFETY: `slots[..self.len]` are initialized unowned slots.
            let flush = unsafe {
                std::slice::from_raw_parts(
                    self.slots.as_ptr().cast::<NonNull<MaybeUninit<Cell>>>(),
                    self.len,
                )
            };
            self.len = 0;
            // SAFETY: every cached slot is uninitialized and exclusively owned by this cache.
            unsafe { CELLS.release_batch(flush) };
        }
    }
}

thread_local! {
    static CELL_CACHE: std::cell::UnsafeCell<CellCache> = const { std::cell::UnsafeCell::new(CellCache::new()) };
}

/// Return every slot this thread's cell cache holds to the shared pool, so the
/// thread's next cell reservation takes the pool's lock.
#[cfg(feature = "unit-check")]
pub fn empty_thread_cells() {
    CELL_CACHE.with(|cache| {
        // SAFETY: thread-local access does not re-enter.
        let cache = unsafe { &mut *cache.get() };
        // SAFETY: `slots[..cache.len]` are initialized unowned slots.
        let flush = unsafe {
            std::slice::from_raw_parts(
                cache.slots.as_ptr().cast::<NonNull<MaybeUninit<Cell>>>(),
                cache.len,
            )
        };
        cache.len = 0;
        // SAFETY: every cached slot is uninitialized and exclusively owned by this cache.
        unsafe { CELLS.release_batch(flush) };
    });
}

/// Fill this thread's cell cache from the shared pool, so the thread's next
/// cell release takes the pool's lock.
#[cfg(feature = "unit-check")]
pub fn fill_thread_cells() {
    CELL_CACHE.with(|cache| {
        // SAFETY: thread-local access does not re-enter.
        let cache = unsafe { &mut *cache.get() };
        let len = cache.len;
        CELLS.reserve_batch(&mut cache.slots[len..]);
        cache.len = CELL_CACHE_CAP;
    });
}

/// Never inlined so a Unit migrating across worker threads never holds a
/// stale TLS address across a stack switch.
#[inline(never)]
fn reserve_cell_slot() -> NonNull<MaybeUninit<Cell>> {
    match CELL_CACHE.try_with(|cache| {
        // SAFETY: thread-local access does not re-enter.
        unsafe { (*cache.get()).pop() }
    }) {
        Ok(slot) => slot,
        Err(_) => CELLS.reserve(),
    }
}

/// # Safety
/// As [`Cells::release`]. Never inlined for worker-migration safety.
#[inline(never)]
unsafe fn release_cell_slot(slot: NonNull<MaybeUninit<Cell>>) {
    if CELL_CACHE
        .try_with(|cache| {
            // SAFETY: thread-local access does not re-enter; caller transfers `slot`.
            unsafe { (*cache.get()).push(slot) };
        })
        .is_err()
    {
        // SAFETY: forwarded caller contract during thread teardown.
        unsafe { CELLS.release(slot) };
    }
}

/// Exclusive raw-pointer owner of a page-allocated [`Cell`], avoiding `Box`
/// noalias retagging over the inline [`OwnerPair`] address stored in `owner`.
pub struct OwnedCell(NonNull<Cell>);

impl OwnedCell {
    pub(super) fn alloc(cell: Cell) -> Self {
        ReservedStorage::new_uninit().write(cell)
    }

    pub fn as_ptr(&self) -> *mut Cell {
        self.0.as_ptr()
    }

    pub fn into_raw(self) -> *mut Cell {
        let ptr = self.0.as_ptr();
        std::mem::forget(self);
        ptr
    }

    /// # Safety
    /// `ptr` came from `into_raw`, and ownership of that `Cell` allocation transfers to the result.
    pub unsafe fn from_raw(ptr: *mut Cell) -> Self {
        // SAFETY: caller transfers an exclusively owned `Cell` allocation.
        Self(unsafe { NonNull::new_unchecked(ptr) })
    }
}

impl std::ops::Deref for OwnedCell {
    type Target = Cell;
    fn deref(&self) -> &Cell {
        // SAFETY: `self` exclusively owns this live `Cell`.
        unsafe { self.0.as_ref() }
    }
}

impl std::ops::DerefMut for OwnedCell {
    fn deref_mut(&mut self) -> &mut Cell {
        // SAFETY: `self` exclusively owns this live `Cell`.
        unsafe { self.0.as_mut() }
    }
}

impl Drop for OwnedCell {
    #[inline(never)]
    fn drop(&mut self) {
        // SAFETY: this last owner settles the cell before returning its slot.
        unsafe {
            self.0.as_ptr().drop_in_place();
            release_cell_slot(self.0.cast());
        }
    }
}

/// Reusable uninitialized heap storage for an isolate's reserved [`Cell`].
pub struct ReservedStorage(NonNull<MaybeUninit<Cell>>);

impl ReservedStorage {
    pub fn new_uninit() -> Self {
        Self(reserve_cell_slot())
    }

    pub fn write(self, cell: Cell) -> OwnedCell {
        let ptr = self.0.as_ptr().cast::<Cell>();
        std::mem::forget(self);
        // SAFETY: `ptr` is valid, aligned, exclusively owned uninitialized `Cell` storage.
        unsafe { ptr.write(cell) };
        // SAFETY: `ptr` is non-null and now initialized.
        OwnedCell(unsafe { NonNull::new_unchecked(ptr) })
    }
}

impl Drop for ReservedStorage {
    fn drop(&mut self) {
        // SAFETY: this sole reservation never initialized the cell.
        unsafe { release_cell_slot(self.0) };
    }
}

const _: () = assert!(std::mem::offset_of!(Cell, cause) == 0);

impl Cell {
    /// The diagnostic stays in the cell across cleanup and task join: an unwrap's
    /// error and a failed `assert`'s operands (PROG-3).
    #[expect(clippy::expect_used, reason = "a cell holds bounded UTF-8")]
    pub fn detail(&self) -> hirsel_core_layout::show::AbortDetail {
        let text = if self.cause.kind() == crate::cause::UNWRAP && self.cause.message.len != 0 {
            let message = &self.cause.message;
            // SAFETY: the live cause pins the initialized UTF-8 prefix it published.
            unsafe { std::slice::from_raw_parts(message.data, message.len as usize) }
        } else if self.cause.kind() == crate::cause::FAIL {
            assert_bytes(self)
        } else {
            &[]
        };
        hirsel_core_layout::show::AbortDetail::from_text(
            std::str::from_utf8(text).expect("rendered detail"),
        )
        .expect("bounded detail")
    }

    /// # Safety
    /// `cell` must be live, exclusively owned and pinned until dropped.
    /// For `Fail`, the detail has at most `ASSERT_DETAIL_BYTES` bytes.
    pub unsafe fn set_detail(cell: *mut Self, detail: hirsel_core_layout::show::AbortDetail) {
        let bytes = detail.as_str().as_bytes();
        // SAFETY: this slot and its prepaid diagnostic have the same lifetime.
        unsafe {
            let write = |payload: *mut u8| {
                ptr::copy_nonoverlapping(bytes.as_ptr(), payload, bytes.len());
                bytes.len()
            };
            if (*cell).cause.kind() == crate::cause::UNWRAP {
                Self::write_unwrap_detail(cell, |payload| write(payload.cast()));
            } else if (*cell).cause.kind() == crate::cause::FAIL {
                Self::write_assert_detail(cell, write);
            }
        }
    }

    /// `cell` is a freshly recorded, exclusively owned, pinned unwrap cause.
    /// `write` initializes the prefix whose length it returns.
    pub(super) unsafe fn write_unwrap_detail(
        cell: *mut Self,
        write: impl FnOnce(*mut DisplayBytes) -> usize,
    ) {
        // SAFETY: the live slot pins its own prepaid diagnostic array.
        unsafe {
            let payload = Cells::payload(NonNull::new_unchecked(cell));
            let len = write(payload);
            (*cell).cause.message.data = if len == 0 {
                ptr::null_mut()
            } else {
                payload.cast()
            };
            (*cell).cause.message.len = len as u64;
        }
    }

    /// `cell` is exclusively owned and pinned and its cause is a `Fail`.
    /// `write` initializes at most `ASSERT_DETAIL_BYTES` and returns the length
    /// of that prefix; the payload's first byte holds the length.
    pub(super) unsafe fn write_assert_detail(
        cell: *mut Self,
        write: impl FnOnce(*mut u8) -> usize,
    ) {
        // SAFETY: the live slot pins its own prepaid diagnostic array; the first
        // byte holds the length and the rest the text.
        unsafe {
            let payload = Cells::payload(NonNull::new_unchecked(cell)).cast::<u8>();
            let len = write(payload.add(1));
            *payload = len as u8;
        }
    }

    /// Store a bounded UTF-8 `Fail` message inline in this cell's prepaid
    /// `DisplayBytes` slot so the cause owns its formatted bytes for its full
    /// lifetime with zero extra allocation and zero shared mutable storage.
    ///
    /// # Safety
    /// `cell` is exclusively owned and pinned, its cause is a `Fail`, and
    /// `bytes` is valid UTF-8 of at most `ASSERT_DETAIL_BYTES` bytes.
    pub(super) unsafe fn write_inline_fail_message(cell: *mut Self, bytes: &[u8]) {
        assert!(bytes.len() <= hirsel_core_layout::show::ASSERT_DETAIL_BYTES);
        // SAFETY: the live slot pins its own prepaid diagnostic array. Byte 0
        // holds an empty assert-detail length (`0`), and bytes `1..1+len` hold
        // the immutable inline `Fail` message for the lifetime of `cell`.
        unsafe {
            let payload = Cells::payload(NonNull::new_unchecked(cell)).cast::<u8>();
            *payload = 0;
            let data = if bytes.is_empty() {
                ptr::null_mut()
            } else {
                let dst = payload.add(1);
                ptr::copy_nonoverlapping(bytes.as_ptr(), dst, bytes.len());
                dst
            };
            (*cell).cause.message = crate::cause::StringMessage {
                data,
                len: bytes.len() as u64,
                capacity: 0,
            };
        }
    }

    /// Store a `Fail` cause whose UTF-8 message lives inline in this cell's
    /// prepaid `DisplayBytes` slot.
    ///
    /// # Safety
    /// This cell is exclusively owned and pinned, has disposed of any previous
    /// message, and `text` is valid UTF-8 of at most `ASSERT_DETAIL_BYTES` bytes.
    pub(crate) unsafe fn set_inline_fail(&mut self, site: u64, text: &[u8]) {
        self.cause = Cause::fail(StringMessage::default(), site);
        // SAFETY: this live slot is exclusively owned and pinned.
        unsafe { Self::write_inline_fail_message(self, text) };
    }

    /// Detached owned copy of a `Fail` message's bytes (PACK-9.7: detached
    /// copies own their backing, with zero truncation).
    pub fn detached_message_bytes(&self) -> Option<Vec<u8>> {
        let msg = self.cause.message()?;
        if msg.len == 0 {
            return Some(Vec::new());
        }
        // SAFETY: live cell keeps either the moved buffer, CauseData R/NX bytes,
        // inline prepaid cell bytes, or immortal host literal bytes alive for `msg.len`.
        Some(unsafe { std::slice::from_raw_parts(msg.data, msg.len as usize) }.to_vec())
    }

    /// Whether this cell's `Fail` message bytes live inline in its own prepaid
    /// `DisplayBytes` slot rather than static/heap/CauseData storage.
    pub fn has_inline_message(&self) -> bool {
        if self.cause.kind() != crate::cause::FAIL
            || self.cause.message.capacity != 0
            || self.cause.message.len == 0
        {
            return false;
        }
        // SAFETY: `self` is a live cell from `CELLS`.
        let inline = unsafe { Cells::payload(NonNull::from(self)).cast::<u8>().add(1) };
        std::ptr::eq(self.cause.message.data, inline)
    }
}

/// Record `Fail(text)` by copying bounded UTF-8 bytes directly into the current
/// unused obligation cell's prepaid `DisplayBytes` slot. Allocates and admits
/// nothing, and keeps the message stable and unaliased for the cell's lifetime.
///
/// # Safety
/// Same obligation and source ownership contract as [`record`]. `text` must be
/// valid UTF-8 of at most `ASSERT_DETAIL_BYTES` bytes.
pub unsafe fn record_fail_inline(context: &mut Context, site: u64, text: &[u8]) {
    let site_owner = if site == 0 {
        ptr::null()
    } else {
        context.site_owner
    };
    let cell = take_cell(context);
    let raw = cell.as_ptr();
    // SAFETY: the freshly taken cell is pinned and exclusively owned, and
    // `site_owner` is pinned by the active execution.
    unsafe {
        (*raw).set_inline_fail(site, text);
        Cell::install_owners(raw, site_owner, ptr::null(), false, false);
    }
    context.causes.append(cell);
}

fn assert_bytes(cell: &Cell) -> &[u8] {
    // SAFETY: a Fail cause's cell wrote the length byte and that prefix when
    // it recorded the cause (`write_assert_detail`).
    unsafe {
        let payload = Cells::payload(NonNull::from(cell)).cast::<u8>();
        std::slice::from_raw_parts(payload.add(1), usize::from(*payload))
    }
}

/// A failed `assert`'s operand detail, read from the cell that holds `cause`.
/// # Safety
/// `cause` is the cause of a live [`Cell`].
#[expect(clippy::expect_used, reason = "a cell holds UTF-8 detail")]
pub unsafe fn assert_detail(cause: &crate::cause::Cause) -> &str {
    if cause.kind() != crate::cause::FAIL {
        return "";
    }
    // SAFETY: a cell's cause is at its start, and the caller's cause is a cell's.
    let cell = unsafe { &*std::ptr::from_ref(cause).cast::<Cell>() };
    std::str::from_utf8(assert_bytes(cell)).expect("rendered assert detail")
}

#[cfg(feature = "unit-check")]
impl Cell {
    pub fn assert_prefix_layout() {
        use hirsel_core_layout::abi_layout::*;
        assert_eq!(std::mem::offset_of!(Cell, cause), CAUSE_CELL_VALUE);
        assert_eq!(std::mem::offset_of!(Cell, next), CAUSE_CELL_NEXT);
    }

    pub fn assert_owner_layout() {
        assert_eq!(std::mem::offset_of!(Cell, cause), 0);
        assert_eq!(std::mem::offset_of!(Cell, next), 32);
        assert_eq!(std::mem::offset_of!(Cell, owner), 40);
    }
}

/// # Safety
/// The sender exclusively owns a resource with no grant, finalizer or owned fields.
pub(crate) unsafe fn cross_resource(pointer: NonNull<u8>, bytes: u64) -> Option<ResourceCharge> {
    // SAFETY: the owner still holds the block before publication.
    let resource = unsafe { &mut *resource_state_checked(pointer) };
    // Funding is Unit-local. Close the unused zero grant in its own Unit.
    let grant = resource.grant.take()?;
    unsafe { grant.end() };
    let (charge, custody) = ResourceCharge::new(bytes);
    resource.custody = Some(custody);
    Some(charge)
}
