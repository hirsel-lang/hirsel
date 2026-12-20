//! Laws of the pinned `__read-source` binding: the pinned executable serves
//! that argv alone, and a missing or substituted one is refused before a seat,
//! a job directory or a byte of the request.
use super::*;
use hirsel_core_ids::hirsel_version::Core;
use std::sync::atomic::AtomicBool;

const ARCHIVE: &[u8] = b"\x07\x00\x06\x00\x17github.com/example/leaf\x01\x00\x00\x00\x09charge-v1\x80\x80\x80\x08\x80\x80\x80 \x80 \x80\x80\x80\x10\x00\x02\x10src/empty.hirsel\x01\x05empty\x00\x0esrc/one.hirsel\x01\x04leaf\x0d// \xe7\x8c\xab\x0a// \xce\xb1\x0a\x00\x00";

fn read(service: &Service, path: &[u8], limit: u64) -> Result<(u64, Vec<u8>), Refusal> {
    read_source::run(
        service,
        crate::CheckLibraryCaps::REGISTRY,
        ARCHIVE,
        &[&[0], path].concat(),
        limit,
        &AtomicBool::new(false),
    )
    .and_then(read_source::answer)
}

fn script(path: &Path, body: &str) {
    std::fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// A service whose `hirsel` is absent, so only the pinned binding can serve a read.
fn pinned_service(dir: &Path, worker: PinnedWorker) -> Service {
    Service::new(
        dir.join("no-hirsel"),
        dir.join("scratch"),
        caps(),
        1,
        0,
        u64::MAX,
    )
    .with_read_source(worker, Core::LOCAL)
}

fn refused_before_any_job(service: &Service, scratch: &Path, expect: &str) {
    match read(service, b"src/one.hirsel", 13) {
        Err(Refusal::Unavailable(message)) => {
            assert!(message.contains(expect), "{message}");
        }
        other => panic!("expected a {expect} refusal, got {other:?}"),
    }
    assert!(!scratch.exists(), "a refused pinned worker opened a job");
}

#[test]
fn the_program_pin_controls_the_installed_compiler_grant() {
    use hirsel_config_schema::install_layout::{LIBEXEC, REGISTRATION};
    let root = tempfile::tempdir().unwrap();
    let compiler = root.path().join("hirsel");
    script(&compiler, "exit 1");
    std::fs::write(root.path().join(REGISTRATION), b"{}").unwrap();
    let helper = root.path().join(LIBEXEC);
    std::fs::create_dir_all(&helper).unwrap();
    let worker = helper.join(read_source::WORKER_NAME);
    std::fs::copy(read_source_worker_path(), &worker).unwrap();
    std::fs::set_permissions(&worker, std::fs::Permissions::from_mode(0o755)).unwrap();
    let digest = worker_digest(&worker).unwrap();
    let settings = GrantSettings::read(None, &[], 2 << 30).unwrap();
    let grant =
        |pin| grant::Designation::with_pins(compiler.clone(), settings.clone(), pin, [0; 32]);
    let read = |grant: &grant::Designation| {
        grant.read_source_cancellable(ARCHIVE, b"\0src/one.hirsel", 13, &AtomicBool::new(false))
    };
    assert_eq!(
        read(&grant([0; 32])),
        (9, read_source::UNBOUND.as_bytes().to_vec())
    );
    let bound = grant(digest.0);
    if let Some(reason) = super::host::missing_confinement() {
        assert!(
            std::env::var_os("HIRSEL_TEST_DELEGATED_CGROUP").is_none(),
            "{reason}"
        );
        assert_eq!(read(&bound).0, 9);
    } else {
        assert_eq!(read(&bound), (0, "// 猫\n// α\n".as_bytes().to_vec()));
    }
    let marker = root.path().join("ran");
    script(&worker, &format!("touch '{}'", marker.display()));
    let (tag, reason) = read(&bound);
    assert_eq!(tag, 9);
    assert!(String::from_utf8_lossy(&reason).contains("substituted"));
    assert!(!marker.exists());
}

/// The pinned source worker serves `__read-source` under the registry's
/// confinement and caps, never the code-generating `hirsel`.
#[test]
fn a_pinned_read_source_worker_serves_reads_confined() {
    let dir = tempfile::tempdir().unwrap();
    let real = read_source_worker_path();
    let staged = dir.path().join("hirsel-read-source");
    std::fs::copy(&real, &staged).unwrap();
    let digest = worker_digest(&real).unwrap();
    let service = pinned_service(
        dir.path(),
        PinnedWorker {
            path: staged,
            digest,
        },
    );
    if let Some(reason) = super::host::missing_confinement() {
        assert!(
            std::env::var_os("HIRSEL_TEST_DELEGATED_CGROUP").is_none(),
            "{reason}"
        );
        assert!(matches!(
            read(&service, b"src/one.hirsel", 13),
            Err(Refusal::Unavailable(_))
        ));
        return;
    }
    assert_eq!(
        read(&service, b"src/one.hirsel", 13),
        Ok((0, "// \u{732b}\n// \u{3b1}\n".as_bytes().to_vec()))
    );
    assert_eq!(read(&service, b"src/two.hirsel", 13).map(|(t, _)| t), Ok(2));
    assert_eq!(
        read(&service, b"src/one.hirsel", 12),
        Err(Refusal::Limit(Limit::Output))
    );
    assert_scratch_empty(&dir.path().join("scratch"));
}

/// The source worker's root limit is above every memory cap, so the host's
/// limit is what refuses memory, and the supervisor answers it as the memory
/// limit rather than an internal failure.
#[test]
fn a_pinned_read_source_worker_over_its_memory_cap_is_a_memory_limit() {
    let dir = tempfile::tempdir().unwrap();
    let real = read_source_worker_path();
    let staged = dir.path().join("hirsel-read-source");
    std::fs::copy(&real, &staged).unwrap();
    let digest = worker_digest(&real).unwrap();
    let service = pinned_service(
        dir.path(),
        PinnedWorker {
            path: staged,
            digest,
        },
    );
    if let Some(reason) = super::host::missing_confinement() {
        assert!(
            std::env::var_os("HIRSEL_TEST_DELEGATED_CGROUP").is_none(),
            "{reason}"
        );
        return;
    }
    let content = vec![7u8; 48 << 20];
    let bounds = crate::CheckLibraryCaps {
        memory_bytes: 32 << 20,
        max_raw_content_bytes: 64 << 20,
        ..crate::CheckLibraryCaps::REGISTRY
    };
    let reply = read_source::run(
        &service,
        bounds,
        &content,
        b"\x00src/one.hirsel",
        13,
        &AtomicBool::new(false),
    );
    assert!(
        matches!(reply, Err(Refusal::Limit(Limit::Memory))),
        "{:?}",
        reply.map(|r| (
            r.status,
            String::from_utf8_lossy(&r.diagnostics).into_owned()
        ))
    );
}

#[test]
fn a_missing_pinned_worker_is_refused_before_any_job() {
    let dir = tempfile::tempdir().unwrap();
    let service = pinned_service(
        dir.path(),
        PinnedWorker {
            path: dir.path().join("hirsel-read-source"),
            digest: ContentHash([7; 32]),
        },
    );
    refused_before_any_job(&service, &dir.path().join("scratch"), "missing");
}

/// A worker whose bytes are not the pinned bytes never runs, whether it was
/// substituted before the first read or after a verified one.
#[test]
fn a_substituted_pinned_worker_is_refused_before_any_job() {
    let dir = tempfile::tempdir().unwrap();
    let scratch = dir.path().join("scratch");
    let pinned = dir.path().join("hirsel-read-source");
    script(&pinned, "exit 0");
    let digest = worker_digest(&pinned).unwrap();
    script(&pinned, "cat >/dev/null; exit 0");
    let service = pinned_service(
        dir.path(),
        PinnedWorker {
            path: pinned.clone(),
            digest,
        },
    );
    refused_before_any_job(&service, &scratch, "substituted");

    // A symlink to an executable with other bytes is the same substitution.
    let other = dir.path().join("other");
    script(&other, "exit 0 ");
    std::fs::remove_file(&pinned).unwrap();
    std::os::unix::fs::symlink(&other, &pinned).unwrap();
    refused_before_any_job(&service, &scratch, "substituted");

    // The verified identity does not outlive a rewrite of the file.
    std::fs::remove_file(&pinned).unwrap();
    script(&pinned, "exit 0");
    assert!(service.executable(read_source::WORKER_ARG).is_ok());
    std::fs::write(&pinned, "#!/bin/sh\nexit 1\n").unwrap();
    refused_before_any_job(&service, &scratch, "substituted");
}

/// Binding `__read-source` leaves every other worker on its own executable.
#[test]
fn the_read_source_binding_serves_that_argv_alone() {
    let dir = tempfile::tempdir().unwrap();
    let pinned = dir.path().join("hirsel-read-source");
    script(&pinned, "exit 0");
    let digest = worker_digest(&pinned).unwrap();
    let hirsel = dir.path().join("hirsel");
    let service = Service::new(hirsel.clone(), dir.path().join("s"), caps(), 1, 0, 0)
        .with_read_source(
            PinnedWorker {
                path: pinned.clone(),
                digest,
            },
            Core::LOCAL,
        );
    let served = |arg| service.executable(arg).unwrap();
    assert_eq!(
        served(read_source::WORKER_ARG),
        std::fs::canonicalize(&pinned).unwrap()
    );
    assert_eq!(served(hirsel_core_ids::module_build::WORKER), hirsel);
}

/// The installed `hirsel-os-worker` is verified against `hirsel-os-worker.pin`
/// before any dependency planning request runs; missing or substituted bytes
/// are refused without spawning it.
#[test]
fn the_os_worker_pin_guards_dependency_planning() {
    use hirsel_config_schema::install_layout::{LIBEXEC, REGISTRATION};
    let root = tempfile::tempdir().unwrap();
    let compiler = root.path().join("hirsel");
    script(&compiler, "exit 1");
    std::fs::write(root.path().join(REGISTRATION), b"{}").unwrap();
    let helper = root.path().join(LIBEXEC);
    std::fs::create_dir_all(&helper).unwrap();
    let worker = helper.join(os_worker::WORKER_NAME);
    let pin = helper.join(os_worker::PIN_NAME);
    let settings = GrantSettings::read(None, &[], 2 << 30).unwrap();
    let request = b"HIRSELDP\x00\x00";
    let (tag, reason) = grant::Designation::new(compiler.clone(), settings.clone()).check(request);
    assert_eq!(tag, 9);
    let reason = String::from_utf8_lossy(&reason);
    assert!(reason.contains(os_worker::WORKER_NAME), "{reason}");
    // Confined workers cannot fork cat. Drain the frame with shell builtins.
    script(
        &worker,
        "while IFS= read -r line; do :; done; printf '\\001ok'",
    );
    std::fs::write(&pin, worker_digest(&worker).unwrap().0).unwrap();
    let bound = grant::Designation::new(compiler, settings);
    if super::host::missing_confinement().is_some() {
        assert!(std::env::var_os("HIRSEL_TEST_DELEGATED_CGROUP").is_none());
    } else {
        assert_eq!(bound.check(request), (1, b"ok".to_vec()));
    }
    let marker = root.path().join("os-worker-ran");
    script(&worker, &format!("touch '{}'", marker.display()));
    let (tag, reason) = bound.check(request);
    assert_eq!(tag, 9);
    let reason = String::from_utf8_lossy(&reason);
    assert!(reason.contains("substituted"), "{reason}");
    assert!(!marker.exists());
}
