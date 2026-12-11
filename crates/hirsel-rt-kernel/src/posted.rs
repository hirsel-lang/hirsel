//! Cross-unit published register (`posted.*`, CONC-15) C ABI stubs.
//!
//! Compiler Slice S0 + S1-C pins the exact C ABI surface (`PostedRoot`, `PostedNew`,
//! `PostedSnapshot`, and the 7 `hirsel_core_posted_*` symbols) so compiler lowering,
//! native link tables, and Runtime Slice S1-R can develop cleanly in parallel.
use crate::Context;

/// Opaque 64-byte cross-unit published register root (implemented in Runtime S1-R).
#[repr(C)]
pub struct PostedRoot {
    _opaque: [u8; 0],
}

/// Multi-word return for `hirsel_core_posted_new` (null handles indicate `Capacity`).
#[repr(C)]
pub struct PostedNew {
    pub publisher: *mut PostedRoot,
    pub reader: *mut PostedRoot,
    pub available: u64,
}

/// Multi-word return for `hirsel_core_posted_read` / `hirsel_core_posted_read_if_newer`.
/// `version == 0` and null `node` denote `None` for `read_if_newer`.
#[repr(C)]
pub struct PostedSnapshot {
    pub version: u64,
    pub node: *mut u8,
}

/// # Safety
/// Live task context and live `Shared[T]` node pointer; transfers `first` only on success.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_posted_new(
    _context: *mut Context,
    _first: *mut u8,
) -> PostedNew {
    crate::run_stop::stop_static(b"PostedUnimplemented")
}

/// # Safety
/// Live `Reader[T]` root pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_posted_reader(_root: *mut PostedRoot) -> *mut PostedRoot {
    crate::run_stop::stop_static(b"PostedUnimplemented")
}

/// # Safety
/// Live task context, live `Publisher[T]` root pointer, and transferred `Shared[T]` node pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_posted_publish(
    _context: *mut Context,
    _root: *mut PostedRoot,
    _node: *mut u8,
) -> u64 {
    crate::run_stop::stop_static(b"PostedUnimplemented")
}

/// # Safety
/// Live `Reader[T]` root pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_posted_read(_root: *mut PostedRoot) -> PostedSnapshot {
    crate::run_stop::stop_static(b"PostedUnimplemented")
}

/// # Safety
/// Live `Reader[T]` root pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_posted_read_if_newer(
    _root: *mut PostedRoot,
    _since: u64,
) -> PostedSnapshot {
    crate::run_stop::stop_static(b"PostedUnimplemented")
}

/// # Safety
/// Live task context and transferred `Publisher[T]` root pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_posted_publisher_drop(
    _context: *mut Context,
    _root: *mut PostedRoot,
) {
    crate::run_stop::stop_static(b"PostedUnimplemented")
}

/// # Safety
/// Live task context and transferred `Reader[T]` root pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_posted_reader_drop(
    _context: *mut Context,
    _root: *mut PostedRoot,
) {
    crate::run_stop::stop_static(b"PostedUnimplemented")
}
