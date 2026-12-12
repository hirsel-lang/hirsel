//! The OS provider for an entry with only Args and output streams.
use super::*;

impl OsProvider {
    pub(crate) fn output_provider(&mut self) -> Provider {
        Provider {
            state: std::ptr::from_mut(self).cast(),
            issue: output_issue,
            deliver,
            // Output requests complete inside issue, even when a write has to
            // leave its worker. They never register a pending provider request.
            ..RETIRED.0
        }
    }
}

unsafe extern "C" fn output_issue(state: *mut u8, request: *mut Request, _: u64) -> Step {
    // SAFETY: the provider pins its state and request through the host call.
    let outcome =
        unsafe { hirsel_rt_kernel::tasks::host_operation(state, request, output_on_stack) };
    Step {
        outcome,
        ..Step::default()
    }
}

pub(super) unsafe extern "C" fn output_on_stack(state: *mut u8, request: *mut Request) -> Outcome {
    // SAFETY: the provider pins its state and request through issue.
    let (os, r) = unsafe { (&*state.cast::<OsProvider>(), &*request) };
    match r.operation {
        STDOUT | STDERR => unsafe {
            off_slot_issue(
                state,
                request,
                hirsel_rt_kernel::units::HostCall::PeerWait,
                issue_stream,
            )
        },
        TERM_SIZE => {
            let fd = if r.mode == 2 {
                os.stderr_fd()
            } else {
                os.stdout.as_ref().map_or(-1, AsRawFd::as_raw_fd)
            };
            Outcome {
                value: crate::host::terminal_size(fd),
                ..Outcome::default()
            }
        }
        _ => Outcome {
            error: IoError::from_errno(libc::EACCES),
            ..Outcome::default()
        },
    }
}

unsafe extern "C" fn issue_stream(state: *mut u8, request: *mut Request) -> Outcome {
    // SAFETY: both the provider and its request stay pinned through this write.
    let (os, r) = unsafe { (&*state.cast::<OsProvider>(), &*request) };
    let fd = if r.operation == STDOUT {
        os.stdout.as_ref().map_or(-1, AsRawFd::as_raw_fd)
    } else {
        os.stderr_fd()
    };
    write::write_stream(fd, r)
}
