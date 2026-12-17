use super::*;
use hirsel_core_ids::dir_rights::DirRights;
use hirsel_rt_host::abi_host::hirsel_core_host_dir_restrict as restrict;
use hirsel_rt_kernel::{
    context,
    unit::files::{self as units, HostFiles, UnitFiles},
};

#[test]
fn served_directory_checks_capabilities_payload_and_failure_phase() {
    let mut p = Port {
        vocab: Vocab::Dir,
        ..Port::default()
    };
    p.handles.insert(0, Handle::new(Kind::Dir));
    let mut request = empty_request(CREATE_LINK, 0, 1);
    request.path = b"n".as_ptr();
    request.path_len = 1;
    request.buffer.data = b"../\xff".as_ptr().cast_mut();
    request.buffer.len = 4;
    request.mode = 8;
    assert!(p.words(&request).is_none());
    p.handles
        .update(&0, |h| h.dir_rights = DirRights::from_bits(15).unwrap());
    for (op, word, mask) in [
        (CREATE_LINK, 31, 8),
        (CREATE_EXECUTABLE, 30, 4),
        (READ_LINK, 29, 1),
        (OPEN_REGULAR, 27, 0),
    ] {
        request.operation = op;
        request.mode = mask;
        if op != CREATE_LINK {
            request.buffer.len = 0;
        }
        request.buffer.capacity = if op == READ_LINK { 5 } else { 0 };
        let words = p.words(&request).unwrap();
        assert_eq!(
            &words[..4],
            &[
                word,
                0,
                1,
                match op {
                    CREATE_LINK => 4,
                    READ_LINK => 5,
                    _ => 0,
                }
            ]
        );
        let mut call = PortCall::new(7, &mut request, 0, words, None);
        // SAFETY: this test pins the request, its name and target through field access.
        let fields = unsafe { fields::dir_fields(&call) };
        assert_eq!(fields[0], b"n");
        assert_eq!(
            fields[1],
            if op == CREATE_LINK {
                b"../\xff".as_slice()
            } else {
                b""
            }
        );
        let err = [2, 0, 0, 0, 0, 0];
        assert_eq!(answer(&p, &call, None, 1, err).unwrap().written, 0);
        let created = answer(&p, &call, None, 12, err);
        if op == CREATE_EXECUTABLE {
            assert_eq!(created.unwrap().written, 1);
        } else {
            assert!(created.is_none());
        }
        if op == READ_LINK {
            assert_eq!(dir_room(&words), 5);
            assert_eq!(
                answer(&p, &call, None, 1, [6, 0, 0, 0, 0, 0])
                    .unwrap()
                    .error,
                IoError::NO_SPACE
            );
            call.staged.extend_from_slice(b"../\xff");
            assert!(answer(&p, &call, None, 1, err).is_none());
            assert!(answer(&p, &call, None, 3, [3, 0, 0, 0, 0, 0]).is_none());
            assert_eq!(
                answer(&p, &call, None, 3, [4, 0, 0, 0, 0, 0])
                    .unwrap()
                    .value,
                4
            );
        }
        request.mode = 0;
        if mask != 0 {
            assert!(p.words(&request).is_none());
        }
    }
    let mut request = empty_request(CLASSIFY_EXECUTABLE, 5, 0);
    p.keys.insert(5, 5);
    p.handles.insert(5, Handle::new(Kind::File));
    assert!(p.words(&request).is_none());
    p.handles
        .update(&5, |h| h.dir_rights = DirRights::from_bits(2).unwrap());
    assert!(p.words(&request).is_none());
    request.mode = 2;
    let words = p.words(&request).unwrap();
    assert_eq!(&words[..2], &[28, 5]);
    let call = PortCall::new(7, &mut request, 5, words, None);
    assert_eq!(
        answer(&p, &call, None, 11, [1, 0, 0, 0, 0, 0])
            .unwrap()
            .value,
        1
    );
    assert!(answer(&p, &call, None, 11, [2, 0, 0, 0, 0, 0]).is_none());
}

#[test]
fn narrowed_served_view_transfers_to_a_unit_and_retires_with_its_generation() {
    let mut files = host_file::Files::default();
    let mut parent = context::new(1 << 22);
    parent.host_files = files.handle().into();
    parent.limit_enter(1 << 20).unwrap();
    parent.limit_enter(65536).unwrap();
    // SAFETY: parent and helper own their contexts and share the parent's live registry.
    unsafe {
        let root =
            cells::provide_dir_view(&mut parent, 128, DirRights::from_bits(15).unwrap()).value;
        let view = restrict(&mut parent, root, 1, 0);
        assert_eq!(view.error, IoError::OK);
        let launch = parent.helper_bindings(1 << 20, units::grants(&parent), None);
        let slot = UnitFiles::new(&launch);
        let mut helper = context::new(1 << 20);
        helper.host_files = HostFiles::Helper(&slot);
        let child = restrict(&mut helper, view.value, 1, 0);
        assert_eq!(child.error, IoError::OK);
        assert_ne!(child.value, view.value);
        assert_eq!(restrict(&mut helper, view.value, 2, 0).error.tag, 2);
        let original = files.registry.resolve_grant(root);
        let transferred = files.registry.resolve_grant(child.value);
        assert_eq!(
            (original.handle, original.provider),
            (transferred.handle, transferred.provider)
        );
        parent.limit_exit();
        parent.limit_enter(65536).unwrap();
        let other = hirsel_core_provide_dir(&mut parent, 128, 0);
        assert_ne!(other.value, root);
        assert!(retired(
            &*files.registry.resolve_grant(child.value).provider
        ));
        assert_eq!(restrict(&mut helper, child.value, 0, 0).error.tag, 2);
        assert_eq!(restrict(&mut helper, other.value, 1, 0).error.tag, 2);
        slot.close(&mut helper);
    }
    parent.limit_exit();
    parent.limit_exit();
}

#[test]
fn served_link_read_commits_only_a_complete_reply() {
    let mut files = host_file::Files::default();
    let mut ctx = context::new(1 << 22);
    ctx.host_files = files.handle().into();
    ctx.limit_enter(1 << 20).unwrap();
    // SAFETY: this test pins the port and its pending request until resume.
    unsafe {
        let root = cells::provide_dir_view(&mut ctx, 4096, DirRights::from_bits(1).unwrap());
        let (provider, handle) = files.registry.resolve(root.written);
        let mut data = [42u8; 5];
        let mut req = empty_request(READ_LINK, handle, 0);
        req.path = b"n".as_ptr();
        req.path_len = 1;
        req.mode = 1;
        req.buffer = Buffer {
            data: data.as_mut_ptr(),
            len: 1,
            capacity: 4,
        };
        for token in [1, 2] {
            assert_eq!(issue(provider.state, &mut req, token).kind, STEP_PENDING);
            let mut next = empty_request(PORT_NEXT, handle, 0);
            let taken = issue(provider.state, &mut next, 10 + token).outcome;
            assert_eq!(taken.written, 1);
            let call = files.registry.held(provider, taken.value, CLOSE_CALL);
            assert_eq!(hirsel_core_call_word(&mut ctx, call, 0, 0).value, 29);
            assert_eq!(
                hirsel_core_call_word(&mut ctx, call, 3, 0).value,
                req.buffer.capacity as u64 - 1
            );
            let target = Buffer {
                data: b"../\xff".as_ptr().cast_mut(),
                len: 4,
                capacity: 0,
            };
            let staged = hirsel_core_port_fill(&mut ctx, root.written, call, &target, 0);
            assert_eq!(staged.value, if token == 1 { 0 } else { 4 });
            assert_eq!(data, [42; 5]);
            let (tag, value) = if token == 1 {
                (R_FAILED, 6)
            } else {
                (R_COUNT, 4)
            };
            let reply =
                hirsel_core_port_reply(&mut ctx, root.written, call, tag, value, 0, 0, 0, 0, 0, 0);
            assert_eq!(
                (reply.status, reply.error, reply.value),
                (0, IoError::OK, 0)
            );
            let out = resume(provider.state, &mut req, token).outcome;
            if token == 1 {
                assert_eq!(
                    (out.error, req.buffer.len, data),
                    (IoError::NO_SPACE, 1, [42; 5])
                );
                req.buffer.capacity = 5;
            } else {
                assert_eq!(
                    (out.error, out.value, req.buffer.len, data),
                    (IoError::OK, 4, 5, *b"*../\xff")
                );
            }
        }
        files.close_all(&mut ctx);
    }
    ctx.limit_exit();
}

#[test]
fn simulated_filesystem_refuses_unsupported_views_before_dispatch() {
    use hirsel_rt_host::abi_host::hirsel_core_host_dir_entry;
    let mut files = host_file::Files::default();
    let mut ctx = context::new(1 << 20);
    ctx.host_files = files.handle().into();
    let grant = files
        .registry
        .grant(hirsel_rt_host::sim_world::fs_provider(), 1);
    let name = Buffer {
        data: b"x".as_ptr().cast_mut(),
        len: 1,
        capacity: 0,
    };
    // SAFETY: this live registry pins the simulated provider. No simulation is active.
    unsafe {
        assert_eq!(restrict(&mut ctx, grant, 0, 0).error.tag, 2);
        let open =
            hirsel_core_host_dir_entry(&mut ctx, OPEN_REGULAR, grant, &name, ptr::null_mut(), 0);
        assert_eq!(
            (open.status, open.error),
            (0, IoError::from_errno(libc::EACCES))
        );
    }
}
