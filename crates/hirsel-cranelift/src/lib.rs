//! The Cranelift backend: CoreIR modules emitted as relocatable ELF objects, for fast
//! development builds.

pub mod core;
pub mod unwind;

mod object;
