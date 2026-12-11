//! Start the provider linked into this private law image.
use super::{OsConfig, bytes};
use hirsel_rt_kernel::{
    abi_sites::SourceTable,
    process::{Entry, View},
};
use hirsel_test_platform::fault::{self, FIXTURE_FLAG, Fixture};

unsafe extern "C" {
    fn hirsel_fault_law_fixture_start(
        config: *const OsConfig,
        sources: *const SourceTable,
        entry: Entry,
        units: bool,
    ) -> u8;
}

/// The launcher pins the config, arguments and source table for startup.
pub(super) unsafe fn start(
    config: *const OsConfig,
    sources: *const SourceTable,
    entry: Entry,
    units: bool,
) -> Option<u8> {
    // SAFETY: inherited from this entry's caller.
    let input = unsafe { &*config };
    if input.args_len == 0 {
        return None;
    }
    // SAFETY: the launcher pins at least one argument.
    let arg = unsafe { bytes(*input.args) };
    let fd = arg.strip_prefix(FIXTURE_FLAG)?;
    let run = || -> std::io::Result<u8> {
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
        // SAFETY: the fixture sees the launch's pinned inputs and private operands.
        Ok(unsafe { hirsel_fault_law_fixture_start(&config, sources, entry, units) })
    };
    Some(run().unwrap_or_else(|error| {
        eprintln!("fault fixture startup: {error}");
        120
    }))
}
