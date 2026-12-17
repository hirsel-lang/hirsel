use super::*;
use hirsel_rt_kernel::provider::Request;
use hirsel_rt_kernel::provider::{Buffer, STEP_PENDING};

#[test]
fn compiler_issue_parks_and_abort_releases_the_call() {
    let operations = operations();
    let binding = operations
        .bind("/absent-hirsel-worker".into(), None, &[])
        .unwrap();
    let mut os = hirsel_rt_host::os::OsProvider::from_streams(None, None);

    let mut call = Call::default();
    // One structurally valid head with no dependencies or history.
    let mut input = Vec::from(64u64.to_le_bytes());
    input.extend([b'0'; 64]);
    input.extend([0; 24]);
    let mut row = Request {
        operation: hirsel_rt_host::provider::CHECK_LIBRARY,
        mode: 0,
        handle: binding.handle,
        site: 0,
        path: (&raw mut call).cast(),
        path_len: 0,
        buffer: Buffer {
            data: input.as_mut_ptr(),
            len: input.len(),
            capacity: input.capacity(),
        },
    };
    let denied = os.provider_with(None, None, None);
    // SAFETY: this live call has no compiler grant and cannot be parked.
    let refusal = unsafe { (denied.issue)(denied.state, &mut row, 7) };
    assert_eq!(
        refusal.outcome.error,
        hirsel_rt_kernel::provider::IoError::from_errno(libc::EACCES)
    );
    assert!(call.pending.is_none());
    assert!(call.reply.is_empty());
    let provider = os.provider_with(None, Some(operations), None);
    // The provider borrows this call only through delivery or abort.
    unsafe {
        assert_eq!(
            (provider.issue)(provider.state, &mut row, 7).kind,
            STEP_PENDING
        );
        (provider.abort)(
            provider.state,
            &mut row,
            7,
            hirsel_rt_kernel::provider::ABORT_CANCEL,
        );
    }
    assert!(call.pending.is_none());
    assert!(call.reply.is_empty());
}

#[test]
fn compiler_settings_runs_registry_validation_hook() {
    let dir = tempfile::tempdir().unwrap();
    let settings = dir.path().join("settings.hcfg");
    std::fs::write(
        &settings,
        "registry.Settings(\n    host: Host(\n        registry: Some(Registry(\n            upload: Some(Upload(frame_bytes: Some(200), total_bytes: Some(100))),\n        )),\n    ),\n)\n",
    )
    .unwrap();
    assert!(hirsel_rt_kernel::tasks::current_task().is_null());
    let error = operations()
        .bind(
            "/absent-hirsel-worker".into(),
            Some(&settings),
            &["host.compiler.workers=0"],
        )
        .err()
        .expect("invalid upload bounds must be rejected by check_upload hook");
    let text = error.to_string();
    assert!(
        text.contains("host.registry.upload.frame_bytes exceeds host.registry.upload.total_bytes"),
        "expected check_upload diagnostic, got: {text}"
    );
    let valid = std::fs::read_to_string(&settings)
        .unwrap()
        .replace("Some(200)", "Some(100)");
    std::fs::write(&settings, valid).unwrap();
    let binding = operations()
        .bind("/absent-hirsel-worker".into(), Some(&settings), &[])
        .unwrap();
    assert_ne!(binding.handle, 0);
    assert!(hirsel_rt_kernel::tasks::current_task().is_null());
}

#[test]
fn an_unbound_compiler_refuses_guest_before_queueing() {
    let operations = operations();
    let binding = operations
        .bind("/absent-hirsel-worker".into(), None, &[])
        .unwrap();
    let mut os = hirsel_rt_host::os::OsProvider::from_streams(None, None);
    let provider = os.provider_with(None, Some(operations), None);
    let mut call = Call::default();
    let mut input = [1u64.to_le_bytes(), 32768u64.to_le_bytes()].concat();
    let mut row = Request {
        operation: hirsel_rt_host::provider::COMPILER_EVALUATE,
        mode: 0,
        handle: binding.handle,
        site: 0,
        path: (&raw mut call).cast(),
        path_len: 0,
        buffer: Buffer {
            data: input.as_mut_ptr(),
            len: input.len(),
            capacity: input.capacity(),
        },
    };
    // SAFETY: the designation, request and call remain live through issue.
    let refusal = unsafe { (provider.issue)(provider.state, &mut row, 7) };
    assert_eq!(refusal.kind, hirsel_rt_kernel::provider::STEP_DONE);
    assert_eq!(refusal.outcome.value, 9);
    assert!(call.reply.is_empty());
    assert!(call.pending.is_none());
}

#[test]
fn compiler_refuses_wrong_role_and_partial_guest_designations() {
    use hirsel_rt_host::entry::CompilerOperations;
    #[repr(C)]
    struct Grant {
        table: *const (),
        source: [u8; 32],
        role: [u8; 8],
        pins: [[u8; 32]; 3],
    }
    // SAFETY: the C initializer starts with the linked static table address.
    let table = unsafe { std::ptr::from_ref(operations()).cast::<*const ()>().read() };
    let mut row = Grant {
        table,
        source: [1; 32],
        role: *b"guest-v1",
        pins: [[2; 32], [3; 32], [4; 32]],
    };
    let bind = |row: &Grant| {
        // SAFETY: this is the aligned entry emitted by the launcher, live through bind.
        let ops = unsafe { &*std::ptr::from_ref(row).cast::<CompilerOperations>() };
        ops.bind("/absent-hirsel-worker".into(), None, &[])
    };
    for bad in [*b"read-src", [0; 8]] {
        row.role = bad;
        assert!(matches!(bind(&row), Err(e) if e.kind() == std::io::ErrorKind::InvalidData));
    }
    row.role = *b"guest-v1";
    for i in 0..3 {
        let pin = std::mem::take(&mut row.pins[i]);
        assert!(matches!(bind(&row), Err(e) if e.kind() == std::io::ErrorKind::InvalidData));
        row.pins[i] = pin;
    }
}
