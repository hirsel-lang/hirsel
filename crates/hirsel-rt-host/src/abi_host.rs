//! Process entry, grants and host provider ABI.

use hirsel_rt_kernel::cause;

/// Closed provider rows resolve the capability or resource provider.
/// Read, read_at, next_entries and mkdtemp can change carrier length.
/// Outcome is value@0, error-tag@8, code@12, written@16, status@24 and kind@25.
/// Stat uses value for size and written for signed modification nanoseconds.
/// Its separate return layout also exposes the inode from the result carrier.
pub use crate::host_ops::{
    hirsel_core_host_dir_entry, hirsel_core_host_dir_restrict, hirsel_core_host_op,
    hirsel_core_host_sleep_until, hirsel_core_host_stat,
};

/// HostFile is an opaque u64 provider handle, with no cell, grant or charge
/// No field offsets are read inline. Open publishes
/// provider identity + native designation in run-owned bookkeeping. File calls
/// retain that provider; explicit CLOSE and mechanical drop consume the key.
/// Drop bypasses cancellation, admits nothing and ignores the close outcome.
/// Remaining files close before grants on return; a run stop skips cleanup and
/// _exit closes OS descriptors. A carrier never escapes its run.
pub use crate::host_file::{
    hirsel_core_host_file, hirsel_core_host_file_open, hirsel_core_hostfile_drop,
};

/// # Safety
/// The live cause owns/pins its message; a nonnull Fail message uses the FORM
/// StringMessage carrier. String bytes are already UTF-8 by source typing.
pub unsafe fn format_cause(cause: &cause::Cause) -> String {
    // SAFETY: same pinned Cause contract; numeric fallback needs no source.
    unsafe { format_cause_at(cause, format_args!("{}", cause.site)) }
}

/// # Safety
/// Same pinned Cause/message contract as format_cause. A `Fail` cause must
/// belong to a live cell (`causes::assert_detail`).
#[cold]
#[cfg_attr(hirsel_runtime_size, optimize(size))]
pub(crate) unsafe fn format_cause_at(
    cause: &cause::Cause,
    site: std::fmt::Arguments<'_>,
) -> String {
    let name = [
        "Overflow",
        "Bounds",
        "Division",
        "Unwrap",
        "Fail",
        "Cancelled",
        "Capacity",
        "OutOfTime",
        "Stack",
    ][cause.kind() as usize];
    // SAFETY: cause chain pins its canonical immutable String carrier and bytes.
    unsafe {
        if let Some(message) = cause.message() {
            let data = if message.len == 0 {
                &[]
            } else {
                std::slice::from_raw_parts(message.data, message.len as usize)
            };
            // A failed `assert(l OP r)` adds its operands, which its cell holds.
            let detail = hirsel_rt_kernel::causes::assert_detail(cause);
            #[expect(
                clippy::disallowed_methods,
                reason = "a cause message is a Hirsel String, UTF-8 by construction"
            )]
            let message = std::str::from_utf8_unchecked(data);
            if detail.is_empty() {
                format!("{name}({message:?}) at {site}")
            } else {
                format!("{name}({message:?}) at {site}: {detail}")
            }
        } else if cause.kind() == cause::UNWRAP && cause.message.len != 0 {
            let bytes = std::slice::from_raw_parts(cause.message.data, cause.message.len as usize);
            #[expect(
                clippy::disallowed_methods,
                reason = "an unwrap's detail is the Show renderer's UTF-8 output, cut on a character boundary"
            )]
            let detail = std::str::from_utf8_unchecked(bytes);
            format!("{name} at {site}: {detail}")
        } else if cause.kind() == cause::OUT_OF_TIME {
            format!("{name}(steps: {}) at {site}", cause.message.data.addr())
        } else if cause.kind() == cause::CAPACITY {
            // `Cause::capacity` keeps `c`'s words in the carrier's data and length.
            let (requested, available) = (cause.message.data.addr(), cause.message.len);
            format!("{name}(requested: {requested}, available: {available}) at {site}")
        } else {
            format!("{name} at {site}")
        }
    }
}
