//! Native law callbacks around the host ABI operations that the fixture checks.
use hirsel_rt_kernel::{
    Context,
    provider::{Buffer, Outcome},
};
use std::sync::OnceLock;

pub(crate) type Operation =
    unsafe extern "C" fn(*mut Context, u8, u64, *mut Buffer, u8, u64) -> Outcome;
pub(crate) type Rename =
    unsafe extern "C" fn(*mut Context, u64, *mut Buffer, *mut Buffer, u64) -> Outcome;
pub(crate) type Operate =
    unsafe extern "C" fn(Operation, *mut Context, u8, u64, *mut Buffer, u8, u64) -> Outcome;
pub(crate) type Move =
    unsafe extern "C" fn(Rename, *mut Context, u64, *mut Buffer, *mut Buffer, u64) -> Outcome;

pub(crate) struct Calls {
    pub(crate) io: Operate,
    pub(crate) op: Operate,
    pub(crate) rename: Move,
    entropy: extern "C" fn() -> bool,
}

pub(crate) static CALLS: OnceLock<Calls> = OnceLock::new();

/// Bind the native fixture for this test process.
#[unsafe(no_mangle)]
pub(crate) extern "C" fn hirsel_fault_law_host_calls(
    io: Operate,
    op: Operate,
    rename: Move,
    entropy: extern "C" fn() -> bool,
) -> bool {
    CALLS
        .set(Calls {
            io,
            op,
            rename,
            entropy,
        })
        .is_ok()
}

pub(crate) fn pin_temp_entropy() -> bool {
    CALLS.get().is_some_and(|calls| (calls.entropy)())
}
