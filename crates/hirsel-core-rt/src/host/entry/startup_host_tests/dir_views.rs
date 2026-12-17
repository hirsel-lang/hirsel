use super::*;
use hirsel_core_ids::{host_op::*, launch::dir_view_slot};
use hirsel_rt_host::{abi_host::*, os::probe};
use hirsel_rt_kernel::provider::Outcome;
use std::ptr::{null, null_mut};

fn bytes(b: &[u8]) -> Buffer {
    Buffer {
        data: b.as_ptr().cast_mut(),
        len: b.len(),
        capacity: 0,
    }
}
fn ok(out: Outcome) -> u64 {
    assert_eq!((out.status, out.error), (0, IoError::OK));
    out.value
}

fn denied(call: impl FnOnce() -> Outcome) {
    probe::CALLS.replace(Some(Vec::new()));
    let out = call();
    assert_eq!(
        (out.status, out.error, out.written),
        (0, IoError::from_errno(libc::EACCES), 0)
    );
    assert!(probe::CALLS.take().unwrap().is_empty());
}

unsafe extern "C" fn exercise(
    ctx: *mut Context,
    cfg: *const Config,
    _: *mut hirsel_rt_kernel::process::MainResult,
) -> u8 {
    // SAFETY: the fixture pins three grants, names and carriers for each synchronous call.
    unsafe {
        let grants = (*cfg).grants;
        let (root, bare, ro) = (*grants, *grants.add(1), *grants.add(2));
        let restrict = |dir, mask| hirsel_core_host_dir_restrict(ctx, dir, mask, 12);
        let entry = |op, dir, name: &[u8], data: *mut Buffer| {
            hirsel_core_host_dir_entry(ctx, op, dir, &bytes(name), data, 13)
        };
        let host = |op, dir, b: *mut Buffer| hirsel_core_host_op(ctx, op, dir, b, 0, 14);
        let classify =
            |key| hirsel_core_host_dir_entry(ctx, CLASSIFY_EXECUTABLE, key, null(), null_mut(), 15);
        for mask in 0..16 {
            let word = ok(restrict(root, mask));
            assert_ne!(word, root);
            assert_ne!(word, ok(restrict(root, mask)));
            for requested in 0..16 {
                if requested & !mask != 0 {
                    denied(|| restrict(word, requested));
                } else {
                    ok(restrict(word, requested));
                }
            }
            denied(|| restrict(word, mask | 16));
            if mask != 0 {
                denied(|| restrict(bare, mask));
            }
            if mask & 12 != 0 {
                denied(|| restrict(ro, mask));
            } else {
                ok(restrict(ro, mask));
            }
        }
        let mut target = bytes(b"../\xff");
        for bad in [b"..".as_slice(), b"/root", b"a/b", b"x\0y", b""] {
            denied(|| entry(CREATE_LINK, root, bad, &mut target));
        }
        for bad in [
            b"".as_slice(),
            b"a\0b",
            &vec![b'a'; hirsel_core_ids::dir_rights::LINK_TARGET_MAX + 1],
        ] {
            denied(|| entry(CREATE_LINK, root, b"bad", &mut bytes(bad)));
        }
        for alias in [bare, ro, root | DIR_READ_ONLY, ok(restrict(root, 3))] {
            denied(|| entry(CREATE_LINK, alias, b"bad", &mut target));
            denied(|| entry(CREATE_EXECUTABLE, alias, b"bad", null_mut()));
        }
        let links = ok(restrict(root, 8));
        let executable = ok(restrict(root, 4));
        denied(|| entry(CREATE_LINK, executable, b"bad", &mut target));
        denied(|| entry(CREATE_EXECUTABLE, links, b"bad", null_mut()));
        let narrow = ok(restrict(root, 1));
        let child = ok(host(OPEN_DIR, narrow, &mut bytes(b"child")));
        denied(|| restrict(child, 2));
        ok(restrict(child, 1));
        assert_eq!(
            host(OPEN_DIR, root, &mut bytes(b"indirect/sub")).error.tag,
            2
        );
        denied(|| entry(CREATE_LINK, child, b"x", &mut target));
        ok(entry(CREATE_LINK, root, b"link", &mut target));
        let exists = entry(CREATE_EXECUTABLE, root, b"link", null_mut());
        assert_eq!((exists.error.tag, exists.written), (3, 0));
        let mut data = [42u8; 5];
        let mut out = Buffer {
            data: data.as_mut_ptr(),
            len: 1,
            capacity: 4,
        };
        denied(|| entry(READ_LINK, bare, b"link", &mut out));
        assert_eq!(
            entry(READ_LINK, ro, b"link", &mut out).error,
            IoError::NO_SPACE
        );
        assert_eq!((out.len, data), (1, [42; 5]));
        out.capacity = 5;
        assert_eq!(ok(entry(READ_LINK, narrow, b"link", &mut out)), 4);
        assert_eq!((out.len, data), (5, *b"*../\xff"));
        let file = ok(entry(CREATE_EXECUTABLE, root, b"program", null_mut()));
        denied(|| classify(file));
        ok(host(WRITE, file, &mut bytes(b"\xff\0")));
        ok(host(CLOSE, file, null_mut()));
        let plain = ok(host(OPEN, root, &mut bytes(b"program")));
        denied(|| classify(plain));
        ok(host(CLOSE, plain, null_mut()));
        #[cfg(target_os = "linux")]
        for dir in [root, bare, narrow, ro] {
            let file = ok(entry(OPEN_REGULAR, dir, b"program", null_mut()));
            if dir == root || dir == ro {
                assert_eq!(ok(classify(file)), 1);
            } else {
                denied(|| classify(file));
            }
            denied(|| host(WRITE, file, &mut bytes(b"bad")));
            out.len = 0;
            ok(host(READ, file, &mut out));
            assert_eq!(&data[..out.len], b"\xff\0");
            ok(host(CLOSE, file, null_mut()));
            denied(|| classify(file));
        }
    }
    0
}

#[test]
fn live_grants_preserve_dir_authority_and_deny_before_delivery() {
    crate::openat2_required::require();
    let f = Fixture::new();
    let root = f.root.path().to_str().unwrap();
    std::fs::create_dir_all(f.root.path().join("child/sub")).unwrap();
    std::os::unix::fs::symlink("child", f.root.path().join("indirect")).unwrap();
    let names = [
        "read_link_data",
        "classify_executable",
        "create_executable",
        "create_link",
    ];
    let all = dir_view_slot(root, false, &names).unwrap();
    let ro = dir_view_slot(root, true, &names[..2]).unwrap();
    let result = f.run_in(
        &[GrantKind::Dir as u8; 3],
        &[all.as_bytes(), root.as_bytes(), ro.as_bytes()],
        &hirsel_core_os_directory_ops,
        1 << 22,
        OsProvider::probe_directory,
        exercise,
    );
    assert_eq!(result, 0, "{}", String::from_utf8_lossy(&f.stderr()));
    assert_eq!(
        std::fs::read(f.root.path().join("program")).unwrap(),
        b"\xff\0"
    );
    assert!(std::fs::symlink_metadata(f.root.path().join("bad")).is_err());
}

#[test]
fn malformed_view_precedes_pending_directory_creation() {
    let f = Fixture::new();
    let missing = f.root.path().join("pending");
    let result = f.run_in(
        &[GrantKind::Dir as u8; 2],
        &[
            missing.as_os_str().as_encoded_bytes(),
            b"\0view:ro:create_link:missing",
        ],
        &hirsel_core_os_directory_ops,
        1 << 22,
        |_, _| panic!("probe ran"),
        entered,
    );
    assert_ne!(result, 0);
    assert!(!missing.exists());
    assert!(!f.root.path().join("main-ran").exists());
}
