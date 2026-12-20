//! The Hirsel client kernel (docs/spec/CLIENT-SPEC.md): the pure step, the types and encodings
//! of its contract, and a nonblocking driver that carries its effects over a WebSocket.
//!
//! A generated Place binding ships this crate as source, so it depends on nothing but std.

pub mod bindings;
pub mod codec;
pub mod frame;
pub mod image;
pub mod kernel;
mod lanes;
pub mod live;
mod offer;
pub mod playout;
pub mod protocol;
#[cfg(hirsel_tap)]
pub mod tap;
