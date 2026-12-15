//! FFI-11 admission of a pinned contained module: its bytes, shape and import
//! bindings, read without compiling it.
#![deny(unused_crate_dependencies)]

#[cfg(test)]
hirsel_guard::install!();

mod admission;
mod boundaries;
mod imports;

pub use admission::{CheckedModule, Export, Names, Reached, admit, admit_with, content_pin};
pub use boundaries::{Allocator, Boundaries, PrivateMemory};
pub use hirsel_core_layout::abi_layout::contained_v4::Lane;
pub use imports::{Bindings, ImportRow, Lanes};
pub use wasmparser::{ExternalKind, ValType, WasmFeatures};

pub const ADMITTED_FEATURES: WasmFeatures = WasmFeatures::WASM2
    .union(WasmFeatures::TAIL_CALL)
    .union(WasmFeatures::EXTENDED_CONST)
    .difference(WasmFeatures::GC_TYPES);
