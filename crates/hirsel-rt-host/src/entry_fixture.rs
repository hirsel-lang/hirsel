//! Start the provider linked into this private law image.
use super::{OsConfig, bytes};
use hirsel_rt_kernel::{
    abi_sites::SourceTable,
    process::{Entry, View},
};
use hirsel_test_platform::fault::{self, FIXTURE_FLAG, Fixture};
use std::ffi::c_void;

type Run = unsafe extern "C" fn(*mut c_void, *const OsConfig) -> u8;

unsafe extern "C" {
    fn hirsel_fault_law_fixture_start(
        config: *const OsConfig,
        names: *const View,
        sources: *const SourceTable,
        entry: Entry,
        units: bool,
        run: Run,
        state: *mut c_void,
    ) -> u8;
}

/// Take the one-use launch plan before invoking the runtime or a scripted provider.
///
/// # Safety
/// The launcher pins the config, arguments, names and source table for startup.
pub unsafe fn start<F: FnOnce(*const OsConfig) -> u8>(
    config: *const OsConfig,
    names: *const View,
    sources: *const SourceTable,
    entry: Entry,
    units: bool,
    run: F,
) -> Option<u8> {
    // SAFETY: inherited from this entry's caller.
    let input = unsafe { &*config };
    if input.args_len == 0 {
        return None;
    }
    // SAFETY: the launcher pins at least one argument.
    let arg = unsafe { bytes(*input.args) };
    let fd = arg.strip_prefix(FIXTURE_FLAG)?;
    let admit = || -> std::io::Result<u8> {
        let fd = std::str::from_utf8(fd)
            .ok()
            .and_then(|fd| fd.parse().ok())
            .filter(|_| input.args_len == 1)
            .ok_or(std::io::ErrorKind::InvalidInput)?;
        // SAFETY: the private startup option transfers the named descriptor.
        let socket = unsafe { fault::inherit(fd)? };
        let operands = Fixture::receive(socket)?.admit()?;
        let args: Vec<_> = operands
            .iter()
            .map(|operand| View {
                data: operand.as_ptr(),
                len: operand.len(),
            })
            .collect();
        let config = OsConfig {
            args: args.as_ptr(),
            args_len: args.len(),
            ..*input
        };
        let mut run = Some(run);
        // SAFETY: the fixture sees the launch's pinned inputs and private operands.
        // It borrows the continuation only during startup and calls it at most once.
        Ok(unsafe {
            hirsel_fault_law_fixture_start(
                &config,
                names,
                sources,
                entry,
                units,
                resume::<F>,
                (&raw mut run).cast(),
            )
        })
    };
    Some(admit().unwrap_or_else(|error| {
        eprintln!("fault fixture startup: {error}");
        120
    }))
}

unsafe extern "C" fn resume<F: FnOnce(*const OsConfig) -> u8>(
    state: *mut c_void,
    input: *const OsConfig,
) -> u8 {
    // SAFETY: start pins and lends its continuation exclusively to the fixture call.
    let run = unsafe { &mut *state.cast::<Option<F>>() };
    run.take().map_or(120, |run| run(input))
}
