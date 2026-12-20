//! FFI-11 admission of a pinned contained module: its bytes, shape and import
//! bindings, read without compiling it.

mod boundaries;
mod check;
mod imports;

pub use boundaries::{Allocator, Boundaries, PrivateMemory};
pub use check::{CheckedModule, Export, Names, Reached, admit_with, content_pin};
pub use hirsel_core_layout::abi_layout::contained_v4::Lane;
pub use imports::{Bindings, ImportRow, Lanes};
pub use wasmparser::ValType;
use wasmparser::WasmFeatures;

pub(super) const ADMITTED_FEATURES: WasmFeatures = WasmFeatures::WASM2
    .union(WasmFeatures::TAIL_CALL)
    .union(WasmFeatures::EXTENDED_CONST)
    .difference(WasmFeatures::GC_TYPES);
