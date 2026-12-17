mod compute;
pub mod native;
pub use compute::{
    C_STACK_BYTES, CallGraph, ENGINE_FRAME_BYTES, ENGINE_SLOT_BYTES, ENGINE_STACK_BUDGET,
    EngineStack, StackRefusal, StackStep, check_compute_abi, check_compute_exports,
    check_compute_packet_fixture_abi, compute_descriptor,
};
#[cfg(feature = "compile")]
use hirsel_contained_admission::CheckedModule;
#[cfg(feature = "compile")]
use wasmtime::{Engine, Result};

/// Configure the precompiler for a target and its Cranelift ISA baseline.
///
/// # Safety
/// The supplied flags must be valid for the target and supported by every host
/// that will run artifacts built by this engine.
#[cfg(feature = "compile")]
pub unsafe fn engine(
    target: &str,
    cranelift_features: impl IntoIterator<Item = &'static str>,
) -> Result<Engine> {
    let mut config = super::engine_config();
    config.target(target)?.cranelift_nan_canonicalization(true);
    for feature in cranelift_features {
        // SAFETY: The caller guarantees the flags are valid for the target.
        unsafe { config.cranelift_flag_enable(feature) };
    }
    Engine::new(&config)
}

#[cfg(feature = "compile")]
pub fn precompile<T>(engine: &Engine, module: &CheckedModule<'_, T>) -> Result<Vec<u8>> {
    engine.precompile_module(module.engine_bytes())
}
