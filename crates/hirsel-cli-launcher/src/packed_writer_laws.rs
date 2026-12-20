use super::*;
use hirsel_code_admission::limits::control_limits;
use std::io::{Read, Write};
use std::os::unix::fs::MetadataExt;
use std::path::Path;

#[test]
fn same_user_cannot_offer_a_compiler_socket_or_a_writable_module() {
    let dir = tempfile::tempdir().unwrap();
    let install = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(std::env::var_os("HIRSEL_PLACE_TEST_INSTALL").unwrap());
    let registration = hirsel_config_schema::install_layout::REGISTRATION;
    std::fs::copy(install.join(registration), dir.path().join(registration)).unwrap();
    let installed = Installed::at(dir.path()).unwrap().unwrap();
    let binary = installed.libexec("pack_host");
    std::fs::create_dir_all(binary.parent().unwrap()).unwrap();
    File::create(binary).unwrap();
    File::create(dir.path().join("hirsel")).unwrap();
    let listener = UnixListener::bind_addr(&host::address(&installed).unwrap()).unwrap();
    let why = host::connect(&installed).unwrap_err();
    assert_eq!(why.kind(), io::ErrorKind::PermissionDenied);
    let (mut client, _) = listener.accept().unwrap();
    assert_eq!(
        client.read(&mut [0]).unwrap(),
        0,
        "source sent before peer verification"
    );
    if let Some(path) = listener.local_addr().unwrap().as_pathname() {
        std::fs::remove_file(path).unwrap();
    }

    let mut supplied = tempfile::tempfile().unwrap();
    supplied.write_all(b"matching bytes").unwrap();
    assert_eq!(
        crate::checked_file::ReadBytes::open(&supplied, 14)
            .err()
            .unwrap()
            .kind(),
        io::ErrorKind::PermissionDenied
    );
}

#[test]
fn invalid_compiler_replies_do_not_become_products() {
    let root = ContentHash([9; 32]);
    let toolchain = ContentHash([3; 32]);
    let key = hirsel_code_admission::packed_build_key(root, toolchain).unwrap();
    let mut temp = tempfile::NamedTempFile::new().unwrap();
    let bytes = b"untrusted bytes";
    temp.write_all(bytes).unwrap();
    let input = File::open(temp.path()).unwrap();
    for (recipe, identity, len) in [
        (toolchain, key, 15),
        (root, root, 15),
        (root, key, 16),
        (root, key, 15),
    ] {
        let reply = Reply::Complete(Metadata {
            recipe,
            toolchain,
            key: identity,
            digest: hirsel_mod::digest(bytes),
            len,
            built: false,
            work: hirsel_meter::trace::AssemblyWork::default(),
        });
        let (client, mut compiler) = UnixStream::pair().unwrap();
        let response = build(
            client,
            root,
            &control_limits(),
            Instant::now() + Duration::from_secs(5),
            &AtomicBool::new(false),
            |_| {
                let _ = read_bounded(&mut compiler, std::mem::size_of::<Request>()).unwrap();
                write_message(
                    &mut compiler,
                    &encode_fixed(&reply).unwrap(),
                    &[input.as_raw_fd()],
                )
                .unwrap();
                Ok(())
            },
        );
        assert!(
            matches!(response, Err(NativeStop::Input(ref why)) if why.kind()==io::ErrorKind::InvalidData)
        );
    }
}

#[test]
fn metadata_round_trips_nonzero_assembly_work_into_tally() {
    let root = ContentHash([11; 32]);
    let toolchain = ContentHash([5; 32]);
    let key = hirsel_code_admission::packed_build_key(root, toolchain).unwrap();
    let bytes = b"sealed packed module payload";
    let mut sealed = hirsel_host_tools::SealedFile::new(c"hirsel-packed-work-test").unwrap();
    std::fs::OpenOptions::new()
        .write(true)
        .open(sealed.path().unwrap())
        .unwrap()
        .write_all(bytes)
        .unwrap();
    sealed.seal().unwrap();
    let expected_work = hirsel_meter::trace::AssemblyWork {
        app_partitions_lowered: 4,
        installed_object_reads: 12,
        std_lowered: 1,
    };
    let reply = Reply::Complete(Metadata {
        recipe: root,
        toolchain,
        key,
        digest: hirsel_mod::digest(bytes),
        len: bytes.len() as u64,
        built: true,
        work: expected_work,
    });
    let (client, mut compiler) = UnixStream::pair().unwrap();
    let tally = hirsel_meter::trace::tally();
    let product = build(
        client,
        root,
        &control_limits(),
        Instant::now() + Duration::from_secs(5),
        &AtomicBool::new(false),
        |_| {
            let _ = read_bounded(&mut compiler, std::mem::size_of::<Request>()).unwrap();
            let ro = File::open(sealed.path().unwrap()).unwrap();
            write_message(
                &mut compiler,
                &encode_fixed(&reply).unwrap(),
                &[ro.as_raw_fd()],
            )
            .unwrap();
            Ok(())
        },
    )
    .unwrap()
    .unwrap();
    assert_eq!(product.meta.work, expected_work);
    hirsel_meter::trace::record_work(product.meta.work);
    assert_eq!(tally.work(), expected_work);
}

#[test]
fn session_cache_capacity_is_bounded_for_memory_limits() {
    assert_eq!(
        host::session_cache_capacity_for_memory_limit(None),
        256 << 20
    );
    assert_eq!(
        host::session_cache_capacity_for_memory_limit(Some(2 << 30)),
        256 << 20
    );
    assert_eq!(
        host::session_cache_capacity_for_memory_limit(Some(8 << 30)),
        256 << 20
    );
    assert_eq!(
        host::session_cache_capacity_for_memory_limit(Some(512 << 20)),
        64 << 20
    );
    assert_eq!(
        host::session_cache_capacity_for_memory_limit(Some(64 << 20)),
        32 << 20
    );
}

#[test]
fn memory_limit_resolution_clamps_to_tighter_cgroup_envelope() {
    let default = hirsel_guard::DEFAULT_LIMIT;
    assert_eq!(host::resolve_memory_limit(None, None), None);
    assert_eq!(host::resolve_memory_limit(None, Some(default)), None);
    assert_eq!(host::resolve_memory_limit(None, Some(default * 2)), None);
    assert_eq!(
        host::resolve_memory_limit(None, Some(2 << 30)),
        Some(2 << 30)
    );
    assert_eq!(
        host::resolve_memory_limit(Some(4 << 30), Some(2 << 30)),
        Some(2 << 30)
    );
    assert_eq!(
        host::resolve_memory_limit(Some(1 << 30), Some(2 << 30)),
        Some(1 << 30)
    );
    assert_eq!(
        host::resolve_memory_limit(Some(8 << 30), None),
        Some(8 << 30)
    );

    let env_for = |raw: Option<&str>, envelope: Option<u64>| {
        let mut command = std::process::Command::new("/usr/bin/true");
        host::apply_memory_limit_with(&mut command, raw.map(Into::into), envelope);
        command
            .get_envs()
            .find(|(k, _)| *k == "HIRSEL_MEMORY_LIMIT")
            .and_then(|(_, v)| v.map(|v| v.to_string_lossy().into_owned()))
    };
    assert_eq!(env_for(None, None), None);
    assert_eq!(env_for(None, Some(default)), None);
    assert_eq!(env_for(None, Some(2 << 30)), Some((2u64 << 30).to_string()));
    assert_eq!(
        env_for(Some("4G"), Some(2 << 30)),
        Some((2u64 << 30).to_string())
    );
    assert_eq!(
        env_for(Some("1G"), Some(2 << 30)),
        Some((1u64 << 30).to_string())
    );
    assert_eq!(env_for(Some("bogus"), Some(2 << 30)), Some("bogus".into()));
}

fn hpack_bytes(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut total = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            total += hpack_bytes(&path);
        } else if path.extension().is_some_and(|ext| ext == "hpack") {
            total += path.metadata().map_or(0, |meta| meta.len());
        }
    }
    total
}

pub(crate) fn separate_receiver(
    install: &Path,
    code: &Path,
    root: ContentHash,
    expected: ContentHash,
) {
    let installed = Installed::at(install).unwrap().unwrap();
    // Installed prebuilt std discovery uses the physical pack_host path, never HOME/TMPDIR.
    assert!(
        Installed::discover(&installed.libexec("pack_host"))
            .unwrap()
            .is_some(),
        "pack_host must discover its kit installation independent of HOME/TMPDIR"
    );
    let staging = tempfile::tempdir().unwrap();
    let writer = Writer::start(&installed, Some(staging.path().to_path_buf())).unwrap();
    let store = CodeStore::new(code);
    let limits = control_limits();
    let until =
        Instant::now() + Duration::from_millis(hirsel_config_schema::host_v1::DEFAULT_ADMISSION_MS);
    let ask = |cancelled| {
        build(
            writer.connect().unwrap(),
            root,
            &limits,
            until,
            &AtomicBool::new(cancelled),
            |channel| send_release_until(channel, &store, root, &limits, until),
        )
    };
    let (a, b) = std::thread::scope(|scope| {
        let a = scope.spawn(|| ask(false));
        let b = scope.spawn(|| ask(false));
        assert!(
            matches!(ask(true), Err(NativeStop::Input(ref e)) if e.kind()==io::ErrorKind::Interrupted)
        );
        (
            a.join().unwrap().unwrap().unwrap(),
            b.join().unwrap().unwrap().unwrap(),
        )
    });
    assert_ne!(
        a.meta.built, b.meta.built,
        "one independent build in the receiver"
    );
    assert_eq!(a.meta.work, b.meta.work, "cached hit carries producer work");
    assert!(
        a.meta.work.app_partitions_lowered > 0,
        "packed build must report non-zero app_partitions_lowered: {:?}",
        a.meta.work
    );
    // Disposable per-request .hpack compilation packs must be unlinked while the
    // writer is still running (only tiny tool-recipe metadata may remain in HOME).
    let retained_hpack = hpack_bytes(staging.path());
    assert!(
        retained_hpack < 64 << 10,
        "packed writer retained {retained_hpack} bytes of .hpack files in staging directory after request completion"
    );
    assert_eq!(a.meta.key, b.meta.key);
    assert_eq!(a.meta.digest, expected);
    assert_eq!(b.meta.digest, expected);
    let inode = |product: &Product| {
        let file = product.file.metadata().unwrap();
        (file.dev(), file.ino())
    };
    assert_eq!(inode(&a), inode(&b));
    drop(writer);
    for product in [a, b] {
        let actual = crate::checked_file::ReadBytes::open(&product.file, product.meta.len).unwrap();
        assert_eq!(hirsel_mod::digest(&actual.bytes), expected);
        let module = hirsel_mod::Module::parse(&actual.bytes).unwrap();
        assert_eq!(module.header.coreir, root);
        crate::toolchain::check_serving_pack7(&module).unwrap();
    }
}

pub(crate) fn session_reuses_compiled_units_and_cleans_up_on_drop(
    install: &Path,
    code: &Path,
    first: ContentHash,
    second: ContentHash,
) {
    assert_ne!(
        first, second,
        "cross-template test requires distinct recipes"
    );
    let installed = Installed::at(install).unwrap().unwrap();
    let store = CodeStore::new(code);
    let limits = control_limits();
    let session_dir = tempfile::tempdir().unwrap();
    let mut session = Session::in_dir(session_dir.path().to_path_buf());
    let a = preflight(&mut session, &installed, &store, first, &limits)
        .unwrap()
        .unwrap();
    assert!(a.meta.built, "first template must compile fresh");
    assert!(
        a.meta.work.app_partitions_lowered > 0,
        "first template must report compiled units: {:?}",
        a.meta.work
    );
    let b = preflight(&mut session, &installed, &store, second, &limits)
        .unwrap()
        .unwrap();
    assert!(
        b.meta.built,
        "second distinct template must build its own module rather than hitting a whole-module product"
    );
    assert_ne!(a.meta.key, b.meta.key);
    let a_again = preflight(&mut session, &installed, &store, first, &limits)
        .unwrap()
        .unwrap();
    assert!(
        !a_again.meta.built,
        "repeat request in the same Session must reuse the cached sealed module"
    );
    assert_eq!(a_again.meta.key, a.meta.key);
    assert_eq!(a_again.meta.digest, a.meta.digest);
    let inode = |product: &Product| {
        let file = product.file.metadata().unwrap();
        (file.dev(), file.ino())
    };
    assert_eq!(inode(&a), inode(&a_again));
    drop(session);
    assert!(
        std::fs::read_dir(session_dir.path())
            .unwrap()
            .next()
            .is_none(),
        "session staging directory must be completely removed on Session drop"
    );
}
