use super::{
    Caps, Limit, Refusal, Service, assert_scratch_empty, caps, grant, read_source,
    read_source_worker_path, real_worker_path, refusal, service, worker,
};

#[test]
fn explicit_tool_refusal_is_distinct_from_worker_termination() {
    assert_eq!(
        refusal(
            "echo '\"ToolRefusal\"'; echo 'link tool refused' >&2; exit 2",
            caps()
        ),
        Refusal::ToolRefusal("link tool refused\n".into())
    );
}

pub(super) fn configured_caps() {
    use super::{CheckLibraryCaps, FILES, GrantSettings, Limit, ModulePolicy, Target, request};
    let dir = tempfile::tempdir().unwrap();
    let request = request(Target::X86_64Linux);
    let source_bytes = (FILES[0].0.len() + FILES[0].1.len()) as u64;
    let module = ModulePolicy::bind(
        Caps {
            input_bytes: source_bytes - 1,
            ..caps()
        },
        1,
        0,
        17,
        2 << 30,
    )
    .unwrap();
    assert_eq!(module.retired_code_bytes(), 17);
    let d = CheckLibraryCaps::REGISTRY;
    let one_worker = d.memory_bytes + d.output_bytes + d.diagnostics_bytes as u64;
    let one_call = d.max_raw_content_bytes + 96 + d.output_bytes;
    assert!(
        GrantSettings::read(
            None,
            &["host.compiler.workers=1"],
            one_worker + one_call - 1
        )
        .is_err()
    );
    assert!(GrantSettings::read(None, &["host.compiler.workers=1"], one_worker + one_call).is_ok());
    let never = module.service(dir.path().join("absent"), dir.path().join("scratch"));
    assert_eq!(never.compile(&request), Err(Refusal::Limit(Limit::Input)));
    assert!(!never.scratch.exists());
    for (workers, queue, retired, memory) in [
        (0, 2, 0, u64::MAX),
        (2, u64::MAX, 0, u64::MAX),
        (1, 0, 1025, 1024),
        (4, 0, 0, caps().memory_bytes * 4),
    ] {
        assert!(ModulePolicy::bind(caps(), workers, queue, retired, memory).is_err());
    }
    let queued = ModulePolicy::bind(
        caps(),
        1,
        3,
        0,
        caps().memory_bytes
            + caps().output_bytes
            + caps().diagnostics_bytes as u64
            + caps().input_bytes,
    )
    .unwrap()
    .service(dir.path().join("absent"), dir.path().into());
    let seat = queued.seat(caps().input_bytes).unwrap();
    assert!(matches!(queued.seat(1), Err(Refusal::Limit(Limit::Memory))));
    drop(seat);
    assert!(queued.seat(1).is_ok());

    let grant = |values: &[&str]| GrantSettings::read(None, values, 2 << 30);
    for name in [
        "raw_bytes",
        "total_bytes",
        "packages",
        "history_bytes",
        "output_bytes",
        "diagnostics_bytes",
        "cpu_seconds",
        "wall_ms",
        "memory_bytes",
    ] {
        let key = format!("host.registry.check.{name}");
        assert!(grant(&[&format!("{key}=0")]).unwrap_err().contains(&key));
    }
    for settings in [
        &[
            "host.registry.check.raw_bytes=9",
            "host.registry.check.total_bytes=8",
        ][..],
        &["host.compiler.workers=7"],
        &["host.compiler.workers=0"],
        &["host.compiler.queue=18446744073709551615"],
        &["host.registry.check.raw_bytes=67108865"],
        &["host.registry.check.packages=4294967296"],
        &["host.registry.check.history_bytes=3"],
    ] {
        assert!(grant(settings).is_err(), "{settings:?}");
    }
    assert_eq!(
        grant(&["host.compiler.workers=1", "host.registry.check.raw_bytes=8"])
            .unwrap()
            .check
            .max_raw_content_bytes,
        8
    );
}

/// The producer keeps custody of its pinned copy and accepted images, and a
/// worker's file limit is its output cap.
#[test]
fn guest_producer_keeps_custody_and_output_cap() {
    use std::sync::atomic::AtomicBool;
    if guest_evaluation_unconfined() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let bounds = Caps {
        cpu_seconds: 30,
        memory_bytes: 512 << 20,
        wall_ms: 60_000,
        input_bytes: 1 << 20,
        output_bytes: 256 << 10,
        ..caps()
    };
    worker::guest::check_custody(bounds);
    // SAFETY: no SIGXFSZ handler; ignored as a CI runner may, restored below.
    let inherited = unsafe { libc::signal(libc::SIGXFSZ, libc::SIG_IGN) };
    let oversized = service(
        dir.path(),
        "exec /usr/bin/printf '%1000000s' '' > artifact",
        bounds,
        1,
        0,
    );
    assert_eq!(
        worker::run_module(
            &oversized,
            0,
            &AtomicBool::new(false),
            grant::module::EVALUATE_WORKER,
            bounds,
            bounds.diagnostics_bytes,
            |_| Ok(()),
        )
        .err(),
        Some(Refusal::Limit(Limit::Output))
    );
    // SAFETY: as above.
    unsafe { libc::signal(libc::SIGXFSZ, inherited) };
    assert_scratch_empty(&dir.path().join("scratch"));
}

#[test]
fn guest_reply_requires_complete_causes_and_bounded_debit() {
    use grant::module::validate_reply;
    let limits = crate::EvaluateLimits {
        steps: 10,
        bytes: 4,
    };
    let frame =
        |tag: u8, spent: u64, data: &[u8]| [&[tag][..], &spent.to_le_bytes(), data].concat();
    let failed = frame(14, 9, b"\x02\0\0\0\x02\0\0\0\xc3\xa9\0\0\0\0");
    for cut in 0..failed.len() {
        assert!(validate_reply(&failed[..cut], limits).is_err());
    }
    for valid in [
        failed.clone(),
        frame(12, 10, b""),
        frame(13, 0, b""),
        frame(0, 10, b"\xffabc"),
    ] {
        assert_eq!(validate_reply(&valid, limits), Ok(()));
    }
    for invalid in [
        frame(0, 1, b"abcde"),
        frame(0, 0, b""),
        frame(0, 11, b""),
        frame(12, 10, b"x"),
        frame(11, 8, b""),
        frame(14, 8, &[0; 4]),
        frame(14, 8, &[255; 4]),
        frame(14, 8, b"\x01\0\0\0\x01\0\0\0\xff"),
        [failed, vec![0]].concat(),
    ] {
        assert_eq!(
            validate_reply(&invalid, limits),
            Err(Refusal::Internal("evaluate worker reply".into()))
        );
    }
}

/// Whether this host runs guest evaluation without OS confinement, which only a
/// host that cannot confine may do: a delegated-cgroup run must confine it.
fn guest_evaluation_unconfined() -> bool {
    if !super::host::CONFINES_GUEST {
        return false;
    }
    let Some(reason) = super::host::missing_confinement() else {
        return false;
    };
    assert!(
        std::env::var_os("HIRSEL_TEST_DELEGATED_CGROUP").is_none(),
        "{reason}"
    );
    true
}

/// A guest evaluate worker reads, writes and connects nothing outside the
/// inputs its supervisor names, and refuses rather than run unconfined.
#[test]
fn guest_evaluate_worker_is_confined_to_its_inputs() {
    use std::os::unix::fs::PermissionsExt;
    use std::sync::atomic::AtomicBool;

    if !super::host::CONFINES_GUEST {
        return;
    }

    let dir = tempfile::tempdir().unwrap();
    let secret = dir.path().join("secret");
    std::fs::write(&secret, b"host secret").unwrap();
    let outside = [
        dir.path().join("escaped"),
        std::env::current_dir().unwrap().join("escaped-guest-write"),
    ];
    let bin = dir.path().join("bin");
    std::fs::create_dir(&bin).unwrap();
    let worker = bin.join("worker");
    let script = format!(
        "#!/usr/bin/python3 -S
import errno, os, socket, sys
def denied(action, *codes):
    try:
        action()
    except OSError as e:
        return e.errno in codes
    return False
if not denied(lambda: open({secret:?}, 'rb').read(1), errno.EACCES):
    sys.stderr.write('read outside its inputs\\n'); sys.exit(1)
for path in {outside:?}:
    if not denied(lambda: open(path, 'wb').write(b'x'), errno.EACCES):
        sys.stderr.write(f'wrote {{path}}\\n'); sys.exit(1)
for family in (socket.AF_INET, socket.AF_INET6, socket.AF_UNIX):
    if not denied(lambda: socket.socket(family, socket.SOCK_STREAM).close(), errno.EPERM):
        sys.stderr.write(f'opened socket {{family}}\\n'); sys.exit(1)
open('own-scratch', 'wb').write(b'x')
sys.stderr.write('confined\\n')",
        secret = secret.display().to_string(),
        outside = outside
            .iter()
            .map(|path| path.display().to_string())
            .collect::<Vec<_>>(),
    );
    std::fs::write(&worker, script).unwrap();
    std::fs::set_permissions(&worker, std::fs::Permissions::from_mode(0o755)).unwrap();
    let scratch = dir.path().join("scratch");
    let bounds = Caps {
        memory_bytes: 128 << 20,
        ..caps()
    };
    let service = Service::new(worker, scratch.clone(), bounds, 1, 0, u64::MAX);
    let evaluate = || {
        worker::run_module(
            &service,
            0,
            &AtomicBool::new(false),
            grant::module::EVALUATE_WORKER,
            bounds,
            bounds.diagnostics_bytes,
            |_| Ok(()),
        )
    };

    if super::host::missing_confinement().is_some() {
        assert!(std::env::var_os("HIRSEL_TEST_DELEGATED_CGROUP").is_none());
        assert!(matches!(evaluate(), Err(Refusal::Unavailable(_))));
    } else {
        let reply = evaluate().unwrap();
        assert!(
            reply.status.success(),
            "{:?}: {}",
            reply.status,
            String::from_utf8_lossy(&reply.diagnostics)
        );
        assert_eq!(reply.diagnostics, b"confined\n");
        assert_scratch_empty(&scratch);
        struct RestoreCgroup;
        impl Drop for RestoreCgroup {
            fn drop(&mut self) {
                super::host::disable_cgroup_for_test(false);
            }
        }
        super::host::disable_cgroup_for_test(true);
        let _restore = RestoreCgroup;
        // Without a delegated cgroup the worker never starts.
        assert!(
            matches!(evaluate(), Err(Refusal::Unavailable(ref why)) if why.contains("cgroup v2")),
        );
    }
    assert_scratch_empty(&scratch);
    for path in &outside {
        assert!(!path.exists(), "{}", path.display());
    }
}

/// Every confined worker installs its own seccomp filter before it reads a
/// request, so it drops the launch filter's exec and seccomp.
#[test]
fn guest_evaluate_worker_seals_before_reading_a_request() {
    if super::host::seccomp_filters(std::process::id()).is_none() {
        return;
    }
    for arg in [
        grant::module::EVALUATE_WORKER,
        crate::check_library::WORKER_ARG,
    ] {
        worker_seals_before_reading_a_request(&super::test_executable("HIRSEL_GUEST_WORKER"), arg);
    }
    worker_seals_before_reading_a_request(&read_source_worker_path(), read_source::WORKER_ARG);
}

#[test]
fn dependency_worker_seals_before_reading_a_request() {
    if super::host::seccomp_filters(std::process::id()).is_some() {
        worker_seals_before_reading_a_request(
            &super::os_worker_path(),
            grant::dependencies::WORKER_ARG,
        );
    }
}

#[test]
fn check_app_worker_seals_before_reading_a_request() {
    if super::host::seccomp_filters(std::process::id()).is_some() {
        worker_seals_before_reading_a_request(&super::os_worker_path(), grant::app::WORKER_ARG);
    }
}

fn worker_seals_before_reading_a_request(executable: &std::path::Path, arg: &str) {
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    let inherited = super::host::seccomp_filters(std::process::id()).unwrap();
    let cwd = tempfile::tempdir().unwrap();
    let mut command = Command::new(executable);
    assert!(super::host::without_new_privs(&mut command));
    let mut worker = command
        .arg(arg)
        .env_clear()
        // As `worker::run` launches every confined worker.
        .env(crate::check_library::SEAL_ENV, "1")
        .current_dir(cwd.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let started = Instant::now();
    let sealed = loop {
        assert!(worker.try_wait().unwrap().is_none(), "{arg} ended unsealed");
        if super::host::seccomp_filters(worker.id()) == Some(inherited + 1) {
            break true;
        }
        if started.elapsed() > Duration::from_secs(60) {
            break false;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    drop(worker.stdin.take());
    worker.wait().unwrap();
    assert!(sealed, "{arg} blocked on its request without sealing");
}

#[test]
fn framed_child_runs_with_designated_resources() {
    use crate::GrantSettings;
    use hirsel_config_schema::install_layout::LIBEXEC;
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let compiler = dir.path().join("hirsel");
    std::fs::write(&compiler, "#!/bin/sh\nexit 1\n").unwrap();
    std::fs::set_permissions(&compiler, std::fs::Permissions::from_mode(0o755)).unwrap();
    let libexec = dir.path().join(LIBEXEC);
    std::fs::create_dir_all(&libexec).unwrap();
    let worker = libexec.join(crate::os_worker::WORKER_NAME);
    let pin = libexec.join(crate::os_worker::PIN_NAME);
    let install = |body: &str| {
        std::fs::write(&worker, body).unwrap();
        std::fs::set_permissions(&worker, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(&pin, crate::worker_digest(&worker).unwrap().0).unwrap();
    };
    let bind = |values: &[&str]| {
        grant::Designation::new(
            compiler.clone(),
            GrantSettings::read(None, values, 2 << 30).unwrap(),
        )
    };
    install(
        r#"#!/usr/bin/python3 -S
import os, resource, sys
sys.stdin.buffer.read()
cpu = resource.getrlimit(resource.RLIMIT_CPU)[0]
sys.stdout.buffer.write(b"\x01" + f"{cpu} {os.environ['HIRSEL_MEMORY_LIMIT']}".encode())
"#,
    );
    let request = b"HIRSELDP\x00\x00";
    if let Some(reason) = super::host::missing_confinement() {
        assert!(std::env::var_os("HIRSEL_TEST_DELEGATED_CGROUP").is_none());
        assert_eq!(bind(&[]).check(request), (9, reason.as_bytes().to_vec()));
        return;
    }
    for (cpu, memory) in [(4, 256 << 20), (40, 640 << 20)] {
        let grant = bind(&[
            &format!("host.registry.check.cpu_seconds={cpu}"),
            &format!("host.registry.check.memory_bytes={memory}"),
        ]);
        assert_eq!(
            grant.check(request),
            (1, format!("{cpu} {memory}").into_bytes())
        );
    }
    let grant = bind(&[]);
    let d = crate::CheckLibraryCaps::REGISTRY;
    assert_eq!(
        grant.check(request),
        (
            1,
            format!("{} {}", d.cpu_seconds, d.memory_bytes).into_bytes()
        )
    );
    install("#!/usr/bin/python3 -S\nimport sys, time\nsys.stdin.buffer.read()\ntime.sleep(10)\n");
    assert_eq!(
        bind(&["host.registry.check.wall_ms=100"]).check(request),
        (5, vec![])
    );
}
