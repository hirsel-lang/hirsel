//! Publication of native images and resident reuse of source positions.
pub mod bundle;
pub(crate) mod detached;
pub(crate) mod positions;
pub use positions::{SourceBindings, bind_object};
#[cfg(test)]
mod tests;

use crate::NativeStop;
use hirsel_core_layout::Target;
use std::path::Path;

/// Validate the linked test executable for its requested target.
pub fn check_structure(executable: &Path, target: &str) -> Result<(), NativeStop> {
    match Target::from_triple(target) {
        Some(Target::Aarch64Darwin) => {
            hirsel_native_link::native_debug::macho_structure(executable)?
        }
        Some(Target::X86_64Linux | Target::Aarch64Linux) => {}
        Some(Target::Aarch64Ios | Target::Aarch64IosSim) | None => {
            return Err(NativeStop::Entry(format!("unsupported target {target}")));
        }
    }
    Ok(())
}
