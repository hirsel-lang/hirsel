//! Arms a test child with the parent-death signal the dev compiler worker
//! arms. Linux sends it when the spawning thread exits, not the process.
use std::{io, os::unix::process::CommandExt, process::Command};

pub(crate) fn arm(command: &mut Command) {
    // SAFETY: `prctl` is async-signal-safe and changes only the child.
    unsafe {
        command.pre_exec(|| {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL, 0, 0, 0) == -1 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
}
