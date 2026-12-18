use super::*;
use hirsel_core_ids::launch::GrantKind;
use hirsel_rt_host::entry::hirsel_core_launch_word;

pub(in crate::tape) fn check_launch_replay() {
    check_describe_replay(false);
}

#[test]
fn describe_with_exec_replays_on_the_unit_pool() {
    // Launching the unit pool with `--hirsel-describe` caches `describe = true`
    // in the process-wide `Memory::launch` `OnceLock`, which leaks into
    // concurrent `OsProcess` tests via `entry::native_metadata` and triggers
    // `run stop: DescribeCapability` (exit 102). Isolate the pool in a child.
    const TEST: &str = "tape::run::tests::describe_with_exec_replays_on_the_unit_pool";
    const CHILD: &str = "HIRSEL_TEST_CHILD_DESCRIBE_UNIT_POOL";
    if std::env::var_os(CHILD).is_some() {
        check_describe_replay(true);
        return;
    }
    let output = hirsel_test_platform::process::command()
        .args(["--exact", TEST])
        .env(CHILD, "1")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "status={:?}\nstdout={}\nstderr={}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("1 passed"),
        "{output:?}"
    );
}

fn check_describe_replay(units: bool) {
    #[derive(Debug, PartialEq)]
    struct Snapshot {
        digest: Vec<u8>,
        target: Vec<u8>,
        n_place: u64,
        explicit: u64,
        wasm_stack: u64,
        revision: Vec<u8>,
        describe: u64,
        grants: Vec<u64>,
        capabilities: usize,
        emitted: bool,
    }
    type HashLanes = [u64; hirsel_core_layout::map_hash::STATE_WORDS];
    thread_local! {
        static OBSERVED: std::cell::RefCell<Vec<(Snapshot, HashLanes)>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    unsafe extern "C" fn entry(
        context: *mut Context,
        config: *const Config,
        _: *mut MainResult,
    ) -> u8 {
        // SAFETY: process startup pins the context, config and launch views through entry.
        unsafe {
            let word = |field, index| hirsel_core_launch_word(context, field, index);
            let mut target = empty_buffer();
            process::hirsel_core_launch_target(context, &mut target);
            let snapshot = Snapshot {
                digest: (0..word(1, 0)).map(|i| word(2, i) as u8).collect(),
                target: std::slice::from_raw_parts(target.data, target.len).to_vec(),
                n_place: word(0, 0),
                explicit: word(16, 0),
                wasm_stack: (*(*(*context).run).launch).foreign.wasm_stack,
                revision: (0..word(17, 0)).map(|i| word(18, i) as u8).collect(),
                describe: word(5, 0),
                grants: (0..(*config).grants_len)
                    .map(|n| *(*config).grants.add(n))
                    .collect(),
                capabilities: (*config).capabilities_len,
                emitted: process::hirsel_core_describe_emit(
                    context,
                    &Buffer {
                        data: b"describe\n".as_ptr().cast_mut(),
                        len: 9,
                        capacity: 0,
                    },
                ),
            };
            OBSERVED
                .with_borrow_mut(|seen| seen.push((snapshot, (*context).map_hash_key.state().0)));
        }
        0
    }
    let scratch = tempfile::tempdir().unwrap();
    let root = scratch.path();
    use std::os::fd::AsRawFd;
    let output = std::fs::File::create(root.join("describe")).unwrap();
    let stderr = std::fs::File::create(root.join("stderr")).unwrap();
    let path = root.join("run.tape");
    let seen = std::sync::Mutex::new(Vec::new());
    for (mode, previous_format) in [(0, false), (1, false), (1, true)] {
        if previous_format {
            // Keep the Run frames and rewrite block zero in format 11, including
            // the trailing key and a valid checksum.
            let bytes = std::fs::read(&path).unwrap();
            let header_end =
                format::BLOCK_HEAD + u32::from_le_bytes(bytes[16..20].try_into().unwrap()) as usize;
            let mut header = bytes[format::BLOCK_HEAD..header_end].to_vec();
            header[..2].copy_from_slice(&11u16.to_le_bytes());
            let tape_id = header[format::TAPE_ID_AT..format::TAPE_ID_AT + 16]
                .try_into()
                .unwrap();
            header.extend_from_slice(&[0; 16]);
            let mut old = format::block(&tape_id, 0, 0, &header);
            old.extend_from_slice(&bytes[header_end + format::BLOCK_CHECK..]);
            std::fs::write(&path, old).unwrap();
        }
        let (target, arguments): (&[u8], &[&[u8]]) = if mode == 0 {
            (
                b"record-target",
                &[
                    b"--hirsel-describe",
                    b"--hirsel-n-place=73",
                    b"--hirsel-set=host.foreign.wasm_stack=65536",
                ],
            )
        } else {
            (b"replay-target", &[b"--hirsel-n-place=1"])
        };
        let args: Vec<_> = arguments
            .iter()
            .map(|a| View {
                data: a.as_ptr(),
                len: a.len(),
            })
            .collect();
        let mut input = config(&args, target, output.as_raw_fd(), stderr.as_raw_fd());
        let requirements = [hirsel_rt_kernel::entry::Requirement {
            kind: GrantKind::Exec as u8,
            index: 0,
        }];
        input.parameters = requirements.as_ptr();
        input.parameters_len = requirements.len();
        input.workers = 1;
        // SAFETY: all startup tables and names remain pinned until the run ends.
        let status = unsafe {
            on_pool(units, mode == 0, &input, &|input| {
                let status = run_taped(
                    input,
                    ptr::null(),
                    ptr::null(),
                    entry,
                    path.as_os_str().as_bytes().to_vec(),
                    mode,
                    c"launch-case".as_ptr(),
                    &[7; 32],
                    &[9; 32],
                    None,
                    None,
                    None,
                    None,
                    units,
                    None,
                );
                seen.lock()
                    .unwrap()
                    .extend(OBSERVED.with(|seen| seen.take()));
                status
            })
        };
        assert_eq!(status, u8::from(previous_format));
    }
    let seen = seen.into_inner().unwrap();
    let [(recorded, record_key), (replayed, replay_key)] = seen.as_slice() else {
        panic!("expected entry once during recording and once during replay");
    };
    assert_eq!(recorded.digest.len(), 32);
    assert_eq!(recorded.target, b"record-target");
    assert_eq!(recorded.n_place, 73);
    assert_eq!(recorded.wasm_stack, 65536);
    assert_eq!(recorded.explicit, 1);
    assert_eq!(recorded.revision, [7; 32]);
    assert_eq!(recorded.describe, 1);
    assert_eq!(recorded.grants, [0]);
    assert_eq!(recorded.capabilities, 0);
    assert!(recorded.emitted);
    assert!(
        record_key != replay_key,
        "replay reused the recording's Map key"
    );
    assert_eq!(replayed, recorded);
    assert_eq!(
        std::fs::read_to_string(root.join("stderr")).unwrap(),
        format!("replay: refused: unsupported tape format 11 (expected {FORMAT})\n")
    );
    assert_eq!(std::fs::read(root.join("describe")).unwrap(), b"describe\n");
}

fn config(args: &[View], target: &[u8], stdout: i32, stderr: i32) -> OsConfig {
    OsConfig {
        root_limit: 1 << 20,
        args: args.as_ptr(),
        args_len: args.len(),
        directories: ptr::null(),
        directories_len: 0,
        grant_mask: 0,
        stdout_fd: stdout,
        stderr_fd: stderr,
        parameters: ptr::null(),
        parameters_len: 0,
        net_rules: ptr::null(),
        net_rules_len: 0,
        directory_ops: std::ptr::null(),
        process_ops: std::ptr::null(),
        socket_activation: std::ptr::null(),
        secret_grants: core::ptr::null(),
        secret_grants_len: 0,
        env_patterns: hirsel_rt_kernel::process::View {
            data: std::ptr::null(),
            len: 0,
        },
        secret_ops: std::ptr::null(),
        env_ops: std::ptr::null(),
        exec_bindings: std::ptr::null(),
        exec_bindings_len: 0,
        exec_ops: std::ptr::null(),
        cred_grants: std::ptr::null(),
        cred_grants_len: 0,
        revision: &[7; 32],
        place: 0,
        compiler_ops: std::ptr::null(),
        stdin_secret_ops: std::ptr::null(),
        cred_ops: std::ptr::null(),
        loaders: std::ptr::null(),
        places_ops: std::ptr::null(),
        place_ops: std::ptr::null(),
        workers: 0,
        foreign_pins: std::ptr::null(),
        foreign_pins_len: 0,
        cores: 0,
        target: View {
            data: target.as_ptr(),
            len: target.len(),
        },
    }
}

#[path = "panic_trace_tests.rs"]
mod panic_trace;

#[test]
fn compiler_library_input_refuses_record_and_replay_before_entry() {
    use std::os::fd::AsRawFd;
    use std::sync::atomic::{AtomicUsize, Ordering};
    static ENTERED: AtomicUsize = AtomicUsize::new(0);
    unsafe extern "C" fn empty(_: *mut Context, _: *const Config, _: *mut MainResult) -> u8 {
        0
    }
    unsafe extern "C" fn open(context: *mut Context, _: *const Config, _: *mut MainResult) -> u8 {
        ENTERED.fetch_add(1, Ordering::SeqCst);
        unsafe { hirsel_rt_host::host_ops::hirsel_core_compiler_library_pipe(context, 1, 0) };
        0
    }

    let dir = tempfile::tempdir().unwrap();
    let stderr_path = dir.path().join("stderr");
    let stderr = std::fs::File::create(&stderr_path).unwrap();
    let mut input = config(&[], b"compiler-tape", -1, stderr.as_raw_fd());
    let names = ["key", "compiler"].map(|text| View {
        data: text.as_ptr(),
        len: text.len(),
    });
    let tape = |name: &str| dir.path().join(name).as_os_str().as_bytes().to_vec();
    let run = |input: &OsConfig, entry, name, mode| unsafe {
        run_taped(
            input,
            names.as_ptr(),
            ptr::null(),
            entry,
            tape(name),
            mode,
            c"compiler-tape".as_ptr(),
            &[7; 32],
            &[9; 32],
            None,
            None,
            None,
            None,
            false,
            None,
        )
    };
    assert_eq!(run(&input, empty, "complete", 0), 0);
    let path = dir.path().join("empty");
    std::fs::write(&path, []).unwrap();
    let source = format!("file:{}", path.display());
    let grant = ["key", &source, "verify"].map(|text| View {
        data: text.as_ptr(),
        len: text.len(),
    });
    input.secret_grants = &grant;
    input.secret_grants_len = 1;
    input.secret_ops = &hirsel_rt_host::secret::hirsel_core_os_secret_ops;
    let requirements =
        [GrantKind::Secret, GrantKind::Compiler].map(|kind| hirsel_rt_kernel::entry::Requirement {
            kind: kind as u8,
            index: 0,
        });
    input.parameters = requirements.as_ptr();
    input.parameters_len = 1;
    input.grant_mask = GrantKind::Secret.bit();
    assert_eq!(run(&input, open, "probe", 0), NOT_STARTED);
    let probe = std::fs::read_to_string(&stderr_path).unwrap();
    assert!(probe.contains("[secret] source file") && probe.contains("is empty"));
    input.parameters_len = requirements.len();
    let credential = ["c", "synthetic-v1", ""].map(|text| View {
        data: text.as_ptr(),
        len: text.len(),
    });
    input.cred_grants = &credential;
    input.cred_ops = &hirsel_rt_host::cred::hirsel_core_os_cred_ops;
    input.cred_grants_len = 1;
    let combined = [
        hirsel_rt_kernel::entry::Requirement {
            kind: GrantKind::Secret as u8,
            index: 0,
        },
        hirsel_rt_kernel::entry::Requirement {
            kind: GrantKind::Cred as u8,
            index: 0,
        },
    ];
    input.parameters = combined.as_ptr();
    input.grant_mask = GrantKind::Secret.bit() | GrantKind::Cred.bit();
    assert_eq!(run(&input, open, "intake", 0), NOT_STARTED);
    assert!(!dir.path().join("intake").exists());
    assert_eq!(run(&input, open, "missing", 1), 1);
    input.cred_grants_len = 0;
    input.parameters = requirements.as_ptr();
    input.grant_mask = GrantKind::Secret.bit() | GrantKind::Compiler.bit();
    assert_eq!(run(&input, open, "combined", 0), NOT_STARTED);
    assert!(!dir.path().join("combined").exists());
    input.secret_grants_len = 0;
    input.parameters = &requirements[1];
    input.parameters_len = 1;
    input.grant_mask = GrantKind::Compiler.bit();
    assert_eq!(run(&input, open, "refused", 0), NOT_STARTED);
    assert_eq!(run(&input, open, "complete", 1), 1);
    assert!(!dir.path().join("refused").exists());
    assert_eq!(ENTERED.load(Ordering::SeqCst), 0);
    assert_eq!(
        &std::fs::read_to_string(stderr_path).unwrap()[probe.len()..],
        concat!(
            "tape: credential source has no recording or replay contract\n",
            "replay: credential source has no recording or replay contract\n",
            "tape: Compiler grant recording and replay are unavailable\n",
            "tape: Compiler grant recording and replay are unavailable\n",
            "replay: Compiler grant recording and replay are unavailable\n"
        )
    );
}

#[test]
fn directory_view_prefix_refuses_before_record_or_replay_io() {
    use std::os::fd::AsRawFd;
    unsafe extern "C" fn empty(_: *mut Context, _: *const Config, _: *mut MainResult) -> u8 {
        0
    }
    let dir = tempfile::tempdir().unwrap();
    let stderr_path = dir.path().join("stderr");
    let stderr = std::fs::File::create(&stderr_path).unwrap();
    let tape = dir.path().join("absent");
    let mut input = config(&[], b"directory-view", -1, stderr.as_raw_fd());
    for slot in [b"\0view:rw:read_link_data:root".as_slice(), b"\0view:\xff"] {
        let directories = [b"ordinary".as_slice(), slot].map(|s| View {
            data: s.as_ptr(),
            len: s.len(),
        });
        input.directories = directories.as_ptr();
        input.directories_len = directories.len();
        for mode in [1, 0] {
            // SAFETY: the fixture pins both slots, identity and launch operands for this call.
            let status = unsafe {
                run_taped(
                    &input,
                    ptr::null(),
                    ptr::null(),
                    empty,
                    tape.as_os_str().as_bytes().to_vec(),
                    mode,
                    c"directory-view".as_ptr(),
                    &[7; 32],
                    &[9; 32],
                    None,
                    None,
                    None,
                    None,
                    false,
                    None,
                )
            };
            assert_eq!(status, NOT_STARTED);
            assert!(!tape.exists());
            assert_eq!(std::fs::read(&stderr_path).unwrap(), b"");
        }
    }
}

#[test]
fn live_directory_operations_refuse_in_recording_and_replay() {
    use hirsel_core_ids::host_op::*;
    use std::os::{fd::AsRawFd, unix::fs::MetadataExt};
    crate::openat2_required::require();
    use std::sync::atomic::{AtomicUsize, Ordering};
    static VISITS: AtomicUsize = AtomicUsize::new(0);
    unsafe extern "C" fn entry(ctx: *mut Context, config: *const Config, _: *mut MainResult) -> u8 {
        use hirsel_rt_host::abi_host::{
            hirsel_core_host_dir_entry, hirsel_core_host_dir_restrict, hirsel_core_host_op,
            hirsel_core_host_stat,
        };
        use hirsel_rt_kernel::provider::Buffer;
        // SAFETY: this task owns the served root and pins its carriers until return.
        unsafe {
            let port = crate::provide::hirsel_core_provide_dir(ctx, 1024, 0);
            let mut name = Buffer {
                data: b"x".as_ptr().cast_mut(),
                len: 1,
                capacity: 0,
            };
            let mut buf = [42u8; 4];
            let mut data = Buffer {
                data: buf.as_mut_ptr(),
                len: 1,
                capacity: 4,
            };
            let denied = IoError::from_errno(libc::EACCES);
            if port.error != IoError::OK
                || hirsel_core_host_dir_restrict(ctx, port.value, 0, 0).error != denied
            {
                return 1;
            }
            let dir = *(*config).grants;
            let stat = hirsel_core_host_stat(ctx, STAT, dir, &mut name, 0, 0);
            let opened = hirsel_core_host_op(ctx, OPEN, dir, &mut name, 0, 0);
            if stat.outcome.error != IoError::OK || opened.error != IoError::OK {
                return 1;
            }
            let classified = hirsel_core_host_dir_entry(
                ctx,
                CLASSIFY_EXECUTABLE,
                opened.value,
                ptr::null(),
                ptr::null_mut(),
                0,
            );
            let closed = hirsel_core_host_op(ctx, CLOSE, opened.value, ptr::null_mut(), 0, 0);
            if (
                classified.status,
                classified.error,
                classified.written,
                closed.error,
            ) != (0, denied, 0, IoError::OK)
            {
                return 1;
            }
            for op in [OPEN_REGULAR, READ_LINK, CREATE_EXECUTABLE, CREATE_LINK] {
                let carrier = if matches!(op, READ_LINK | CREATE_LINK) {
                    &raw mut data
                } else {
                    ptr::null_mut()
                };
                let out = hirsel_core_host_dir_entry(ctx, op, port.value, &name, carrier, 0);
                if (out.status, out.error, out.written, data.len, buf) != (0, denied, 0, 1, [42; 4])
                {
                    return 1;
                }
            }
        }
        VISITS.fetch_add(1, Ordering::SeqCst);
        0
    }
    let dir = tempfile::tempdir().unwrap();
    let stderr = std::fs::File::create(dir.path().join("stderr")).unwrap();
    let tape = dir.path().join("legacy");
    let mut input = config(&[], b"legacy", -1, stderr.as_raw_fd());
    let root = dir.path().join("root");
    std::fs::create_dir(&root).unwrap();
    let path = root.join("x");
    let file = std::fs::File::create(&path).unwrap();
    file.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(2))
        .unwrap();
    let mut expected = vec![0];
    expected.extend_from_slice(&2_000_000_000u64.to_le_bytes());
    expected.extend_from_slice(&file.metadata().unwrap().ino().to_le_bytes());
    drop(file);
    let req = hirsel_rt_kernel::entry::Requirement {
        kind: GrantKind::Dir as u8,
        index: 0,
    };
    let slot = root.as_os_str().as_bytes();
    let directory = View {
        data: slot.as_ptr(),
        len: slot.len(),
    };
    input.parameters = &req;
    input.parameters_len = 1;
    input.directories = &directory;
    input.directories_len = 1;
    input.directory_ops = &hirsel_rt_host::os::hirsel_core_os_directory_ops;
    for mode in [0, 1] {
        // SAFETY: the fixture pins the identity and launch operands until completion.
        let status = unsafe {
            run_taped(
                &input,
                ptr::null(),
                ptr::null(),
                entry,
                tape.as_os_str().as_bytes().to_vec(),
                mode,
                c"legacy".as_ptr(),
                &[7; 32],
                &[9; 32],
                None,
                None,
                None,
                None,
                false,
                None,
            )
        };
        assert_eq!(
            status,
            0,
            "{}",
            std::fs::read_to_string(dir.path().join("stderr")).unwrap()
        );
        assert_eq!(VISITS.load(Ordering::SeqCst), mode as usize + 1);
        if mode == 0 {
            crate::tape::writer::flush();
            let frames = crate::tape::tests::tape_frames(&std::fs::read(&tape).unwrap());
            let mut stat = None;
            for frame in frames {
                if let Frame::Op { op, out, .. } = frame {
                    assert!(!(81..=85).contains(&op));
                    if op == STAT {
                        assert!(stat.replace(out.payload).is_none());
                    }
                }
            }
            assert_eq!(stat, Some(expected.clone()));
            std::fs::remove_file(&path).unwrap();
        }
    }
}
