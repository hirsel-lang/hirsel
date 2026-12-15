/// Let a spawned compiler worker seal itself with seccomp, as the compiler
/// service does: the filter only installs under no_new_privs.
#[cfg(target_os = "linux")]
fn without_new_privs(command: &mut std::process::Command) {
    use std::os::unix::process::CommandExt as _;
    // SAFETY: the closure makes one async-signal-safe system call.
    unsafe {
        command.pre_exec(|| {
            if libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
}

/// Darwin has no seccomp seal to prepare for.
#[cfg(not(target_os = "linux"))]
fn without_new_privs(_command: &mut std::process::Command) {}
