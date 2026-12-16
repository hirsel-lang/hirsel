use super::*;
use hirsel_rt_host::{
    entry,
    runner_bindings::{hirsel_core_place_leave, hirsel_core_serving_entry},
};
use hirsel_rt_kernel::process::View;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;

#[test]
fn process_reader_and_dev_require_launcher_streams() {
    const CASE: &str = "HIRSEL_TEST_FACTORY";
    let Some(case) = std::env::var_os(CASE) else {
        for case in [
            "writer",
            "reader",
            "dev",
            "missing",
            "zero",
            "manager",
            "no_front",
            "no_scratch",
            "no_generation",
            "ordinary",
        ] {
            let scratch = tempfile::tempdir().unwrap();
            let (mut front, child_front) = UnixStream::pair().unwrap();
            let (mut control, child_control) = UnixStream::pair().unwrap();
            let mut command = hirsel_test_platform::process::command();
            command
                .args([
                    "--exact",
                    &format!(
                        "{}::process_reader_and_dev_require_launcher_streams",
                        module_path!().split_once("::").unwrap().1
                    ),
                ])
                .env(CASE, case)
                .env("HIRSEL_HOST_PID", std::process::id().to_string())
                .env("HIRSEL_SCRATCH", scratch.path());
            if case == "no_scratch" {
                command.env_remove("HIRSEL_SCRATCH");
            }
            if case != "missing" {
                command.env("HIRSEL_CONTROL_FD", "4");
            }
            use std::os::unix::process::CommandExt;
            let no_front = case == "no_front";
            let store = std::fs::File::open(scratch.path()).unwrap();
            // SAFETY: duplicate above the destination slots first, in this child only.
            unsafe {
                command.pre_exec(move || {
                    let sources = [
                        if no_front {
                            store.as_raw_fd()
                        } else {
                            child_front.as_raw_fd()
                        },
                        child_control.as_raw_fd(),
                        store.as_raw_fd(),
                    ]
                    .map(|fd| libc::fcntl(fd, libc::F_DUPFD_CLOEXEC, 16));
                    for (fd, slot) in sources.into_iter().zip([7, 4, 5]) {
                        if fd < 0 || libc::dup2(fd, slot) < 0 {
                            return Err(std::io::Error::last_os_error());
                        }
                    }
                    Ok(())
                });
            }
            let out = command.output().unwrap();
            drop(command);
            assert!(
                out.status.success() && String::from_utf8_lossy(&out.stdout).contains("1 passed;"),
                "{case}: {} {}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            let mut seen = vec![];
            front.read_to_end(&mut seen).unwrap();
            control.read_to_end(&mut seen).unwrap();
            assert_eq!(
                seen,
                if matches!(case, "writer" | "reader" | "dev") {
                    b"FC".as_slice()
                } else {
                    b"".as_slice()
                },
                "{case}"
            );
        }
        return;
    };
    let view = |s: &str| View {
        data: s.as_ptr(),
        len: s.len(),
    };
    let mut args = vec![view("--hirsel-generation=17")];
    if case == "no_generation" {
        args.clear();
    }
    if case == "zero" {
        args[0] = view("--hirsel-generation=0");
    }
    if case == "writer" || case == "missing" {
        args.push(view("--hirsel-wake"));
    }
    if case == "dev" {
        args.push(view("--hirsel-dev-store"));
    }
    let directory = view(".");
    let req = hirsel_rt_kernel::entry::Requirement {
        kind: GrantKind::Places as u8,
        index: 0,
    };
    let config = entry::OsConfig {
        root_limit: 1 << 20,
        place: u64::from(case != "ordinary"),
        args: args.as_ptr(),
        args_len: args.len(),
        target: view("scope"),
        directories: &directory,
        directories_len: usize::from(case == "dev"),
        parameters: &req,
        parameters_len: usize::from(case == "manager"),
        stdout_fd: 1,
        stderr_fd: 2,
        ..Default::default()
    };
    // SAFETY: the isolated launcher owns the designated slots and pins all views.
    let opened = unsafe { entry::hirsel_core_os_process_new(&config) };
    if case != "writer" && case != "reader" && case != "dev" {
        assert!(opened.process.is_null());
        return;
    }
    assert!(!opened.process.is_null(), "{:?}", opened.error);
    unsafe extern "C" fn factory(ctx: *mut Context, _: *const Config, _: *mut MainResult) -> u8 {
        unsafe {
            let mut choice = 0;
            if enter_factory(ctx, &mut choice) != 0 || choice != 1 {
                return 1;
            }
            let key = hirsel_core_serving_entry(ctx, 4);
            let Some(startup) = hirsel_rt_host::runner_bindings::serving_input(ctx, key) else {
                return 1;
            };
            if startup.reader() != (std::env::var_os("HIRSEL_TEST_FACTORY").unwrap() == "reader")
                || crate::process::hirsel_core_startup_scratch(ctx, key) == 0
                || hirsel_rt_host::runner_bindings::hirsel_core_prepare_session(ctx) != 0
            {
                return 1;
            }
            if startup.reader() {
                for role in [2, 5, 6, 9, 10, 14, 15, 16, 17] {
                    if crate::process::hirsel_core_seat_right(
                        ctx,
                        0,
                        role,
                        if role == 10 { key } else { 0 },
                    ) != 0
                    {
                        return 1;
                    }
                }
                let mut out = std::mem::MaybeUninit::uninit();
                if hirsel_rt_host::places::hirsel_core_place_link_accept(
                    ctx,
                    key,
                    1 << 16,
                    out.as_mut_ptr(),
                    0,
                )
                .value
                    != 4
                {
                    return 1;
                }
            }
            for (handle, byte) in [
                (crate::process::hirsel_core_front_session(ctx, key), b'F'),
                (
                    crate::process::hirsel_core_lifecycle_session(ctx, key),
                    b'C',
                ),
            ] {
                if handle == 0
                    || libc::write(
                        (*(*ctx).host_files.open()).fd(handle),
                        (&raw const byte).cast(),
                        1,
                    ) != 1
                {
                    return 1;
                }
            }
            hirsel_core_place_leave(ctx)
        }
    }
    unsafe {
        let config = entry::hirsel_core_os_process_config(opened.process);
        let status = crate::process::hirsel_core_run(config, factory);
        entry::hirsel_core_os_process_free(opened.process);
        assert_eq!(status, 0);
    }
}

#[test]
fn entry_is_bound_before_activation_and_cannot_cross_executions() {
    use hirsel_rt_host::runner_bindings::hirsel_core_place_enter;
    use hirsel_rt_kernel::run_stop::ExecutionScope;
    unsafe extern "C" fn unexpected(ctx: *mut Context, _: *mut u8, _: u64) -> u8 {
        unsafe {
            (*(*(*ctx).run).state.cast::<usize>()) += 1;
        }
        1
    }
    let mut os = hirsel_rt_host::os::OsProvider::from_streams(None, None);
    let provider = os.provider();
    let scratch = tempfile::tempdir().unwrap();
    let dir = hirsel_rt_kernel::entry::Grant {
        kind: GrantKind::Dir as u8,
        handle: os.grant(scratch.path()).unwrap(),
        provider: &provider,
        terminal: false,
    };
    let launch = Metadata::source("test", 8, false).with_serving_generation(22);
    let stale = Metadata::source("test", 8, false).with_serving_generation(21);
    let mut prior = 0;
    for _ in 0..2 {
        let execution = Execution::contained();
        let _scope = unsafe { ExecutionScope::enter(&execution) };
        let mut calls = 0usize;
        let mut config = Config {
            launch: &launch,
            capabilities: &dir,
            capabilities_len: 1,
            ..test_config((&raw mut calls).cast())
        };
        let mut files = hirsel_rt_host::host_file::Files::default();
        let mut ctx = hirsel_rt_kernel::context::new(1 << 20);
        ctx.host_files = files.handle().into();
        ctx.run = &raw const config;
        assert_eq!(unsafe { hirsel_core_serving_entry(&ctx, 4) }, 0);
        let (front, mut peer) = UnixStream::pair().unwrap();
        let (control, _host) = UnixStream::pair().unwrap();
        let startup = Arc::new(
            entry::ServingStartup::new(front, control, 1.try_into().unwrap(), &launch, None)
                .unwrap(),
        );
        execution.install_serving_startup(startup.clone()).unwrap();
        assert_eq!(
            Execution::contained()
                .install_serving_startup(startup)
                .unwrap_err()
                .kind(),
            std::io::ErrorKind::AlreadyExists
        );
        let reject = |parent: &Context| {
            // Each failed task consumes its own prepaid cause cell.
            let mut ctx = hirsel_rt_kernel::context::new(1 << 20);
            hirsel_rt_kernel::causes::task_start(&mut ctx).unwrap();
            let mut files = hirsel_rt_host::host_file::Files::default();
            ctx.host_files = files.handle().into();
            ctx.run = parent.run;
            let mut choice = 0;
            assert_eq!(
                unsafe {
                    hirsel_core_place_enter(
                        &mut ctx,
                        &mut choice,
                        unexpected as *const () as usize,
                        32,
                        8,
                        0,
                        8,
                    )
                },
                1
            );
            assert_eq!(choice, 0);
        };
        config.launch = &raw const stale;
        reject(&ctx);
        assert_eq!(calls, 0);
        config.launch = &raw const launch;
        let mut choice = 0;
        assert_eq!(unsafe { enter_factory(&mut ctx, &mut choice) }, 0);
        assert_eq!(choice, 1);
        for role in [0, 1, 2, 3, 5, 6, u64::MAX] {
            assert_eq!(unsafe { hirsel_core_serving_entry(&ctx, role) }, 0);
        }
        let key = unsafe { hirsel_core_serving_entry(&ctx, 4) };
        assert_ne!(key, 0);
        assert_ne!(key, prior);
        assert_eq!(unsafe { hirsel_core_serving_entry(&ctx, 4) }, 0);
        reject(&ctx);
        assert_eq!(calls, 0);
        assert_eq!(
            unsafe { crate::process::hirsel_core_front_session(&mut ctx, prior) },
            0
        );
        config.launch = &raw const stale;
        assert_eq!(
            unsafe { crate::process::hirsel_core_front_session(&mut ctx, key) },
            0
        );
        config.launch = &raw const launch;
        peer.write_all(b"v").unwrap();
        unsafe {
            let handle = crate::process::hirsel_core_front_session(&mut ctx, key);
            assert_ne!(handle, 0);
            let mut byte = 0u8;
            assert_eq!(
                libc::read(
                    (*ctx.host_files.open()).fd(handle),
                    (&raw mut byte).cast(),
                    1
                ),
                1
            );
            assert_eq!(byte, b'v');
            assert_eq!(hirsel_core_place_leave(&mut ctx), 0);
            assert_eq!(
                crate::process::hirsel_core_lifecycle_session(&mut ctx, key),
                0
            );
        }
        prior = key;
    }
}

pub(super) fn dev_stream(a: &Execution, startup_a: &Arc<entry::ServingStartup>) -> UnixStream {
    let mut issuer = startup_a.open_dev_control().unwrap();
    assert_eq!(
        startup_a.open_dev_control().unwrap_err().kind(),
        std::io::ErrorKind::AlreadyExists
    );
    assert!(startup_a.take_dev_control().is_none());
    issuer
        .write_all([1u64, 2, 3, 0].map(u64::to_le_bytes).as_flattened())
        .unwrap();
    a.install_serving_startup(startup_a.clone()).unwrap();
    assert_eq!(
        startup_a.open_dev_control().unwrap_err().kind(),
        std::io::ErrorKind::PermissionDenied
    );

    issuer
}

pub(super) unsafe fn check_dev_stream(ctx: *mut Context, entry: u64, expected: u8) -> bool {
    unsafe {
        if crate::process::hirsel_core_seat_right(ctx, 2, HUB_PLACES_RIGHT, entry + 1) != 0 {
            return false;
        }
        let dev = crate::process::hirsel_core_seat_right(ctx, 2, HUB_PLACES_RIGHT, entry);
        if (dev != 0) != (expected == b'x')
            || crate::process::hirsel_core_seat_right(ctx, 2, HUB_PLACES_RIGHT, entry) != 0
        {
            return false;
        }
        if dev != 0 {
            let fd = (*(*ctx).host_files.open()).fd(dev);
            let mut command = [0u8; 32];
            if libc::read(fd, command.as_mut_ptr().cast(), 32) != 32
                || command.as_slice() != [1u64, 2, 3, 0].map(u64::to_le_bytes).as_flattened()
                || libc::write(fd, command.as_ptr().cast(), 24) != 24
            {
                return false;
            }
        }
    }
    true
}

pub(super) fn check_ack(mut issuer: UnixStream) {
    let mut ack = [0u8; 24];
    issuer.read_exact(&mut ack).unwrap();
    assert_eq!(
        ack.as_slice(),
        [1u64, 2, 3].map(u64::to_le_bytes).as_flattened()
    );
}
