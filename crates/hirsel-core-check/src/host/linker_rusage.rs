use std::path::PathBuf;
use std::process::Command;

#[cfg(target_os = "linux")]
pub fn canary_log() -> Option<PathBuf> {
    hirsel_core_ids::dev_diag::DevDiag::CanaryRusageLog
        .get()
        .map(PathBuf::from)
}

#[cfg(not(target_os = "linux"))]
pub fn canary_log() -> Option<PathBuf> {
    None
}

#[cfg(not(target_os = "linux"))]
pub fn output_with_rusage(
    command: &mut Command,
    _log: &std::path::Path,
) -> std::io::Result<std::process::Output> {
    command.output()
}

#[cfg(target_os = "linux")]
pub fn output_with_rusage(
    command: &mut Command,
    log: &std::path::Path,
) -> std::io::Result<std::process::Output> {
    use std::fs::OpenOptions;
    use std::io::{self, Read, Write};
    use std::os::unix::process::ExitStatusExt as _;
    use std::process::{ExitStatus, Output, Stdio};

    let mut log = OpenOptions::new().append(true).open(log)?;
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let pid = child.id();
    let stdout_pipe = child.stdout.take().unwrap();
    let mut stderr_pipe = child.stderr.take().unwrap();
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let streams = std::thread::scope(|scope| {
        let reader = scope.spawn(|| {
            let mut pipe = stdout_pipe;
            pipe.read_to_end(&mut stdout)
        });
        let result = stderr_pipe.read_to_end(&mut stderr);
        drop(stderr_pipe);
        reader.join().unwrap().and(result)
    });

    let mut status = 0;
    let mut usage = std::mem::MaybeUninit::<libc::rusage>::uninit();
    loop {
        // SAFETY: this is our unreaped child and both out pointers are valid.
        // Nothing else waits on Child. Dropping it doesn't wait a second time.
        if unsafe { libc::wait4(pid.cast_signed(), &mut status, 0, usage.as_mut_ptr()) } >= 0 {
            break;
        }
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::Interrupted {
            return Err(error);
        }
    }
    // SAFETY: a successful blocking wait4 filled usage for this child.
    let peak = unsafe { usage.assume_init() }.ru_maxrss;
    log.write_all(format!("{pid} {peak}\n").as_bytes())?;
    streams?;
    Ok(Output {
        status: ExitStatus::from_raw(status),
        stdout,
        stderr,
    })
}
