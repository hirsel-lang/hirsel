use hirsel_rt_host::host::directory_view::{CreateError, DirRights, DirView, LinkError};
use std::fs::{self, File, Permissions};
use std::io::{self, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{PermissionsExt, symlink};

fn move_aside(dir: &std::path::Path, from: &str, to: &str) {
    #[expect(
        clippy::disallowed_methods,
        reason = "swap a test path under an open descriptor without publishing data"
    )]
    fs::rename(dir.join(from), dir.join(to)).unwrap();
}

fn selection(mask: u8) -> DirRights {
    DirRights::from_bits(mask).unwrap()
}

fn root(path: &std::path::Path, mask: u8) -> DirView {
    DirView::new(File::open(path).unwrap().into(), selection(mask), false).unwrap()
}

fn denied<T>(result: io::Result<T>) {
    assert_eq!(result.err().unwrap().raw_os_error(), Some(libc::EACCES));
}

#[test]
fn independent_directory_rights_survive_only_authorized_descent() {
    crate::openat2_required::require();
    let scratch = tempfile::tempdir().unwrap();
    let p = scratch.path();
    fs::create_dir(p.join("child")).unwrap();
    fs::write(p.join("child/data"), [0xff]).unwrap();
    fs::set_permissions(p.join("child/data"), Permissions::from_mode(0o610)).unwrap();
    symlink("../data", p.join("child/link")).unwrap();
    let bare = DirView::new(File::open(p).unwrap().into(), DirRights::default(), false).unwrap();
    for bit in [1, 2, 4, 8] {
        denied(bare.child(b"child", selection(bit)));
    }
    for mask in 0..16 {
        let view = root(p, mask);
        let ro = DirView::new(File::open(p).unwrap().into(), selection(mask), true);
        assert_eq!(ro.is_ok(), mask < 4);
        for requested in 0..16 {
            let child = view.child(b"child", selection(requested));
            if requested & !mask != 0 {
                denied(child);
                continue;
            }
            let child = child.unwrap();
            for (access, effective) in [(&child, requested), (&child.read_only(), requested & 3)] {
                let mut out = [0; 7];
                let read = access.read_link(b"link", &mut out);
                if effective & 1 != 0 {
                    assert_eq!(read.unwrap(), 7);
                    assert_eq!(&out, b"../data");
                } else {
                    assert!(
                        matches!(read, Err(LinkError::Io(e)) if e.raw_os_error() == Some(libc::EACCES))
                    );
                }
                let file = access.open_regular(b"data").unwrap();
                if effective & 2 != 0 {
                    assert!(file.executable().unwrap());
                } else {
                    denied(file.executable());
                }
                let exe = access.create_executable(b"exe");
                if effective & 4 != 0 {
                    drop(exe.unwrap());
                    fs::remove_file(p.join("child/exe")).unwrap();
                } else {
                    assert!(
                        matches!(exe, Err(CreateError::Before(e)) if e.raw_os_error() == Some(libc::EACCES))
                    );
                    assert!(!p.join("child/exe").exists());
                }
                let link = access.create_link(b"new", b"missing");
                if effective & 8 != 0 {
                    link.unwrap();
                    fs::remove_file(p.join("child/new")).unwrap();
                } else {
                    denied(link);
                    assert!(fs::symlink_metadata(p.join("child/new")).is_err());
                }
            }
        }
    }
}

#[test]
fn pinned_parent_and_opaque_links_never_redirect_or_return_a_prefix() {
    crate::openat2_required::require();
    let scratch = tempfile::tempdir().unwrap();
    let p = scratch.path();
    fs::create_dir(p.join("old")).unwrap();
    fs::create_dir(p.join("replacement")).unwrap();
    let parent = root(p, 15);
    let pinned = parent.child(b"old", selection(15)).unwrap();
    move_aside(p, "old", "moved");
    symlink("replacement", p.join("old")).unwrap();
    #[cfg(target_os = "linux")]
    denied(parent.child(b"old", selection(15)));
    #[cfg(target_vendor = "apple")]
    assert!(matches!(
        parent
            .child(b"old", selection(15))
            .err()
            .unwrap()
            .raw_os_error(),
        Some(libc::EACCES | libc::ELOOP)
    ));
    for bad in [
        b"".as_slice(),
        b".",
        b"..",
        b"/abs",
        b"old/name",
        b"x\0y",
        b"../escape",
    ] {
        denied(parent.create_link(bad, b"opaque"));
        assert!(
            matches!(parent.create_executable(bad), Err(CreateError::Before(e)) if e.raw_os_error() == Some(libc::EACCES))
        );
        assert!(
            matches!(parent.read_link(bad, &mut [0; 32]), Err(LinkError::Io(e)) if e.raw_os_error() == Some(libc::EACCES))
        );
        denied(parent.open_regular(bad));
    }
    for bad in [
        b"".as_slice(),
        b"target\0tail",
        &vec![b'a'; libc::PATH_MAX as usize],
    ] {
        assert!(pinned.create_link(b"new", bad).is_err());
        assert!(fs::symlink_metadata(p.join("moved/new")).is_err());
    }
    // APFS requires a UTF-8 entry name. The target remains opaque on either host.
    #[cfg(target_vendor = "apple")]
    let leaf = b"link";
    #[cfg(target_os = "linux")]
    let leaf = b"\xfe";
    let dest = p.join("moved").join(std::ffi::OsStr::from_bytes(leaf));
    for target in [b"/abs/\xff".as_slice(), b"../missing", b"a//b/./c"] {
        pinned.create_link(leaf, target).unwrap();
        assert_eq!(fs::read_link(&dest).unwrap().as_os_str().as_bytes(), target);
        let mut out = vec![0xcd; target.len() + 1];
        assert!(matches!(
            pinned.read_link(leaf, &mut out[2..]),
            Err(LinkError::NoSpace)
        ));
        assert_eq!(out, vec![0xcd; target.len() + 1]);
        assert_eq!(pinned.read_link(leaf, &mut out[1..]).unwrap(), target.len());
        assert_eq!(&out[1..], target);
        assert_eq!(
            pinned
                .create_link(leaf, b"other")
                .unwrap_err()
                .raw_os_error(),
            Some(libc::EEXIST)
        );
        assert!(
            matches!(pinned.create_executable(leaf), Err(CreateError::Before(e)) if e.raw_os_error() == Some(libc::EEXIST))
        );
        assert_eq!(fs::read_link(&dest).unwrap().as_os_str().as_bytes(), target);
        fs::remove_file(&dest).unwrap();
    }
    let mut created = File::from(pinned.create_executable(b"program").unwrap());
    created.write_all(b"\x00\xff").unwrap();
    assert_eq!(fs::read(p.join("moved/program")).unwrap(), b"\x00\xff");
    assert_eq!(
        created.metadata().unwrap().permissions().mode() & 0o7777,
        0o700
    );
    assert_eq!(fs::read_dir(p.join("replacement")).unwrap().count(), 0);
}

#[test]
fn mode_failure_preserves_created_phase_and_never_unlinks_a_replacement() {
    crate::openat2_required::require();
    let scratch = tempfile::tempdir().unwrap();
    let p = scratch.path();
    let view = root(p, 4);
    let failure = view.create_with_mode(b"x", |_| {
        move_aside(p, "x", "original");
        fs::write(p.join("x"), b"replacement").unwrap();
        Err(io::Error::from_raw_os_error(libc::EPERM))
    });
    assert!(
        matches!(failure, Err(CreateError::Created(e)) if e.raw_os_error() == Some(libc::EPERM))
    );
    assert_eq!(fs::metadata(p.join("original")).unwrap().len(), 0);
    assert_eq!(fs::read(p.join("x")).unwrap(), b"replacement");
    assert!(
        matches!(view.create_executable(b"x"), Err(CreateError::Before(e)) if e.raw_os_error() == Some(libc::EEXIST))
    );
    assert!(matches!(
        view.create_with_mode(b"no-mode", |_| Ok(())),
        Err(CreateError::Created(_))
    ));
}

#[cfg(target_os = "linux")]
#[test]
fn regular_capture_binds_bytes_and_classification_before_a_name_swap() {
    use std::io::Read;
    crate::openat2_required::require();
    let scratch = tempfile::tempdir().unwrap();
    let p = scratch.path();
    let view = root(p, 2);
    fs::write(p.join("file"), b"original").unwrap();
    fs::set_permissions(p.join("file"), Permissions::from_mode(0o601)).unwrap();
    let pin = view.pin_regular(b"file").unwrap();
    move_aside(p, "file", "old");
    fs::write(p.join("next"), b"different").unwrap();
    symlink("next", p.join("file")).unwrap();
    denied(view.open_regular(b"file"));
    let file = pin.open().unwrap();
    assert!(file.executable().unwrap());
    let mut bytes = vec![];
    File::from(file.into_fd()).read_to_end(&mut bytes).unwrap();
    assert_eq!(bytes, b"original");
    assert!(!view.open_regular(b"next").unwrap().executable().unwrap());
    let fifo = std::ffi::CString::new(p.join("fifo").as_os_str().as_bytes()).unwrap();
    // SAFETY: fifo is a live terminated path inside scratch.
    assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
    let _peer = File::options()
        .read(true)
        .write(true)
        .open(p.join("fifo"))
        .unwrap();
    linux::refuses_without_opening(&view, &p.join("fifo"));
}

#[test]
fn open_regular_sets_nonblock_and_cloexec_and_refuses_special_files() {
    use std::io::Read;
    use std::os::fd::AsRawFd;
    crate::openat2_required::require();
    let scratch = tempfile::tempdir().unwrap();
    let p = scratch.path();
    let view = root(p, 2);
    fs::write(p.join("secret"), b"ok").unwrap();
    fs::create_dir(p.join("sub")).unwrap();
    symlink("secret", p.join("link")).unwrap();
    let fifo = std::ffi::CString::new(p.join("fifo").as_os_str().as_bytes()).unwrap();
    // SAFETY: fifo is a live NUL-terminated path inside scratch.
    assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
    let _peer = File::options()
        .read(true)
        .write(true)
        .open(p.join("fifo"))
        .unwrap();
    denied(view.open_regular(b"link"));
    denied(view.open_regular(b"sub"));
    denied(view.open_regular(b"fifo"));
    let fd = view.open_regular(b"secret").unwrap().into_fd();
    // SAFETY: fd is an owned open descriptor.
    let fl = unsafe { libc::fcntl(fd.as_raw_fd(), libc::F_GETFL) };
    // SAFETY: fd is an owned open descriptor.
    let fd_flags = unsafe { libc::fcntl(fd.as_raw_fd(), libc::F_GETFD) };
    assert!(fl >= 0 && fl & libc::O_NONBLOCK != 0);
    assert!(fd_flags >= 0 && fd_flags & libc::FD_CLOEXEC != 0);
    let mut bytes = Vec::new();
    File::from(fd).read_to_end(&mut bytes).unwrap();
    assert_eq!(bytes, b"ok");
}

#[cfg(target_os = "linux")]
mod linux;
