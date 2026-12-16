use super::*;
use hirsel_core_contained::wasmtime::OutOfMemory;
use std::process::Command;

#[expect(
    clippy::disallowed_methods,
    reason = "a test runs the program it built, under the selected ARM runner when there is one"
)]
fn child() -> Command {
    let executable = std::env::current_exe().unwrap();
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

#[test]
fn crossing_allocations_are_constant() {
    // The global allocator also sees other test threads in this process.
    let output = child()
        .args([
            "--ignored",
            "--exact",
            "measure::import_floor",
            "--test-threads=1",
            "--nocapture",
        ])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("verified 900 entries"), "{stdout}");
}

#[test]
fn import_crossing_allocations_are_constant() {
    // The global allocator also sees other test threads in this process.
    let output = child()
        .args([
            "--ignored",
            "--exact",
            "imports::tests::crossing_allocations_child",
            "--test-threads=1",
            "--nocapture",
        ])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stdout).contains("crossings allocate nothing"));
}

#[test]
#[ignore = "isolated host-memory grow refusal, invoked by the named parent"]
fn memory_grow_host_oom_child() {
    let mut state = State::default();
    unwrap_host(state.memory_grow_failed(Error::from(OutOfMemory::new(64 << 10))));
    panic!("memory_grow_failed returned on OutOfMemory");
}

#[test]
fn memory_grow_failed_stops_on_host_memory_only() {
    let mut state = State::default();
    assert!(
        state
            .memory_grow_failed(Error::msg("Memory maximum size exceeded"))
            .is_ok()
    );
    let output = child()
        .args([
            "--ignored",
            "--exact",
            "tests::memory_grow_host_oom_child",
            "--test-threads=1",
        ])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(102), "{output:?}");
    assert_eq!(output.stderr, b"run stop: HostMemory\n");
}

#[test]
#[ignore = "isolated Wasmtime fault-handler chaining check, invoked by the named parent"]
fn wasmtime_engine_chains_over_armed_fault_handler_child() {
    use hirsel_rt_kernel::{code::CodePin, fiber};

    unsafe extern "C" fn unexpected_replacement(_: libc::c_int) {}

    fiber::arm_embedded().unwrap();
    let slots = Arc::new(slots::Creator(Arc::new(slots::Slots::new(64 << 20))));
    let engine = fiber::with_chained_fault_installer(|| {
        ImageEngine::new(
            slots.clone(),
            slots,
            hirsel_core_ids::foreign_settings::FIBER_BYTES as usize,
            64 << 10,
            CodePin::empty(),
        )
    })
    .unwrap()
    .unwrap();
    drop(engine);

    // Subsequent arm_embedded checks must succeed with Wasmtime's trap handler chaining
    // over Hirsel's fault handler.
    assert_eq!(fiber::arm_embedded(), Ok(()));

    // Genuine unexpected replacement must still fail closed with FaultHandlerReplaced.
    unsafe {
        let mut act: libc::sigaction = std::mem::zeroed();
        act.sa_sigaction = unexpected_replacement as *const () as usize;
        libc::sigemptyset(&mut act.sa_mask);
        assert_eq!(
            libc::sigaction(libc::SIGSEGV, &act, std::ptr::null_mut()),
            0
        );
    }
    assert_eq!(
        fiber::arm_embedded(),
        Err(fiber::ArmError::FaultHandlerReplaced)
    );
}

#[test]
fn wasmtime_engine_chains_over_armed_fault_handler() {
    let output = child()
        .args([
            "--ignored",
            "--exact",
            "tests::wasmtime_engine_chains_over_armed_fault_handler_child",
            "--test-threads=1",
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "wasmtime_engine_chains_over_armed_fault_handler_child failed: {output:?}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
