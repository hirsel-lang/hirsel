#[cfg(test)]
hirsel_guard::install!();

pub mod abi_layout;
mod apple_records;
pub mod charge;
pub mod component;
#[doc(hidden)]
pub mod contained_witness;
pub mod cross;
pub mod driver_abi;
pub mod event;
pub mod flow;
mod foreign;
pub mod isa;
pub mod law;
pub mod map_hash;
pub mod map_index;
mod recipe;
mod shape;
pub mod show;
pub mod source_positions;
pub mod stack;
pub mod steps;
mod target;
pub mod writer;

pub use foreign::next_foreign_handle;
pub use target::{AppleRecord, Arch, BuildTarget, Os, OutputKind, Target};

use recipe::Pos;
pub(crate) use recipe::RecipeRow;
pub use recipe::{
    Cleanup, Encoding, Fixed, Layout, LayoutError, POINTER, PhysicalLayout, Recipe, Size, Tag,
    case_of, compute, field_size,
};
pub use shape::{
    Body, Carried, Case, Field, FieldTy, FuncRef, Handle, PtRef, Repr, Row, Scalar, Shape, SigRef,
    Ty, TypeRef, Vector, Width,
};

#[cfg(test)]
mod tests;

pub const COMPUTE_WIRE_BYTES_MAX: u32 = 1024 * 1024 * 1024;
pub const FRAME_LIST_LINK_BYTES: u64 = 24;

/// Low bit marks uncharged static `FrozenBytes`; capacity word holds length.
pub const FROZEN_STATIC_UNCHARGED: u64 = 1;

/// Loaded String literal capacity tag; bit 63 stays clear for variant niches while odd heap capacities stay exact.
pub const STRING_LITERAL_TAG: u64 = (1 << 62) | 1;

const STRING_LITERAL_TAG_MASK: u64 = (1 << 63) | STRING_LITERAL_TAG;

pub const fn is_string_literal_capacity(capacity: u64) -> bool {
    capacity & STRING_LITERAL_TAG_MASK == STRING_LITERAL_TAG
}
