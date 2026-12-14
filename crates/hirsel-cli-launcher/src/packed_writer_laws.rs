use super::*;
use hirsel_core_driver::code_admission::limits::control_limits;
use std::io::{Read, Write};
use std::os::unix::fs::MetadataExt;
use std::path::Path;

#[test]
fn same_user_cannot_offer_a_compiler_socket_or_a_writable_module() {
    let dir = tempfile::tempdir().unwrap();
    let install = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(std::env::var_os("HIRSEL_PLACE_TEST_INSTALL").unwrap());
    let registration = hirsel_pkg::installed::REGISTRATION;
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
    let key = hirsel_core_driver::native::recipe_build::packed_build_key(root, toolchain).unwrap();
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

pub(crate) fn separate_receiver(
    install: &Path,
    code: &Path,
    root: ContentHash,
    expected: ContentHash,
) {
    let installed = Installed::at(install).unwrap().unwrap();
    let writer = Writer::start(&installed, false).unwrap();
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
        hirsel_core_driver::module_placement::check_serving_pack7(&module).unwrap();
    }
}
