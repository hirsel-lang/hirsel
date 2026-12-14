//! Outcomes that end an owned stream operation before issue.
use crate::host_file;
use hirsel_rt_kernel::{Context, provider::*};

/// `NetError.NoSpace`: a stream receive with no room to append a byte.
pub(crate) const NO_SPACE: Outcome = Outcome {
    error: IoError { tag: 14, code: 0 },
    value: 0,
    written: 0,
    status: 0,
    kind: 0,
};

pub(crate) const RESET: Outcome = Outcome {
    error: IoError { tag: 5, code: 0 },
    value: 0,
    written: 0,
    status: 0,
    kind: 0,
};

pub(super) unsafe fn write_spent(files: *mut host_file::Files, key: u64) -> bool {
    unsafe {
        (*files)
            .tls_writes
            .get(&(key & !3))
            .is_some_and(|write| write.spent)
    }
}

/// A stream receive with no room is refused before issue: a zero count
/// means end of stream only when the receive could have appended a byte.
pub(super) fn no_room(buffer: &Buffer, max_receive: u64) -> bool {
    max_receive == 0 || buffer.appendable().capacity <= buffer.len
}

/// `NetError.NoSpace` for a receive with no room, or the cancellation due
/// at this provider entry.
/// # Safety
/// The caller owns this task's entry and context.
pub(super) unsafe fn refuse_no_room(context: *mut Context, site: u64) -> Outcome {
    unsafe {
        hirsel_rt_kernel::process::deny_describe_capability(context);
        hirsel_rt_kernel::tasks::before_provider_entry();
        if hirsel_rt_kernel::tasks::check_cancel(context, site) != 0 {
            return Outcome::CANCELLED;
        }
    }
    NO_SPACE
}
