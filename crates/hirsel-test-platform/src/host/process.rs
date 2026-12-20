use std::{
    ffi::OsStr,
    process::{Command, Output},
};

pub fn command() -> Command {
    command_for(std::env::current_exe().unwrap().as_os_str())
}

pub fn command_for(executable: &OsStr) -> Command {
    #[cfg(all(target_arch = "aarch64", target_os = "linux"))]
    {
        let runner = std::env::var_os("HIRSEL_QEMU_AARCH64")
            .expect("ARM runtime tests require an explicit HIRSEL_QEMU_AARCH64");
        let sysroot = std::env::var_os("HIRSEL_AARCH64_SYSROOT")
            .expect("ARM runtime tests require an explicit HIRSEL_AARCH64_SYSROOT");
        let mut command = Command::new(runner);
        command.arg("-L").arg(sysroot).arg(executable);
        command
    }
    #[cfg(not(all(target_arch = "aarch64", target_os = "linux")))]
    Command::new(executable)
}

/// Returns `true` in the parent after the isolated child passes, `false` in the child.
pub fn run_isolated(test: &str) -> bool {
    const CASE: &str = "HIRSEL_TEST_ISOLATED_CASE";
    if std::env::var_os(CASE).as_deref() == Some(OsStr::new(test)) {
        return false;
    }
    let mut child = command();
    child.env(CASE, test);
    run_exactly(child, test);
    true
}

pub fn run_exactly(mut child: Command, test: &str) {
    let output = child
        .args(["--exact", test, "--format=terse"])
        .output()
        .unwrap();
    assert_exact_pass(test, &output);
}

pub fn assert_exact_pass(test: &str, output: &Output) {
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && stdout.contains("test result: ok. 1 passed;"),
        "{test}: {}\n{stdout}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
}

/// A resident peak in KiB: `ru_maxrss` is KiB on Linux and bytes on macOS.
pub fn peak_kib(usage: &libc::rusage) -> i64 {
    #[cfg(target_os = "linux")]
    return usage.ru_maxrss;
    #[cfg(target_vendor = "apple")]
    return usage.ru_maxrss >> 10;
}
