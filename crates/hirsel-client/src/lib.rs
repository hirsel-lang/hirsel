//! Workspace wire types shared by the launcher and runtime laws.
//! The customer SDK kernel ships separately from tools/sdk-bindings.

pub mod codec;
pub mod protocol;
#[cfg(hirsel_tap)]
pub mod tap;
