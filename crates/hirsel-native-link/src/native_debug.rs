//! Native debug objects, detached identities and source positions.
mod detached;
mod dsym;
mod elf;
mod macho;
#[cfg(any(test, feature = "test-dwarf"))]
mod positions;
mod side;

pub use detached::{Identity, ImageDigest, SymbolSource, format as object_format, resolve_symbols};
pub use dsym::file as dsym;
pub use macho::{executable_uuid, macho_structure};
#[cfg(any(test, feature = "test-dwarf"))]
pub use positions::source_positions;
pub use side::{Located, ProductLocations, SourceBindings, bind, bind_linked};

/// Section name for linked native DWARF alongside the generated Hirsel unit.
pub fn linked_dwarf_section(name: &str) -> String {
    format!(".hirsel_native{name}")
}
