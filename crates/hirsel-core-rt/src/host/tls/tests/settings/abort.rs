//! Observe the final local write from the other end of the stream.
use super::*;
use crate::shared_detach_tests::scalar_u64_layout;
use hirsel_rt_host::os_tls::test_session;
use hirsel_rt_kernel::channel::*;

const TARGET: u64 = 31;
const OTHER: u64 = 47;
const MISSING: IoError = IoError {
    tag: 8,
    code: libc::ENOENT as u32,
};

fn pair(run: &mut Run) -> (u64, TcpStream) {
    let socket = listener();
    let key = run.connect(socket.local_addr().unwrap().port());
    let peer = crate::loopback::accept_local(&socket).unwrap();
    let halves = unsafe { hirsel_core_net_split(&raw mut *run.context, key, 0) };
    assert_eq!(halves.error, IoError::OK);
    (key, peer)
}

fn with_set(run: &mut Run, action: impl FnMut(*mut Context, u64)) {
    type Action<'a> = &'a mut dyn FnMut(*mut Context, u64);
    unsafe extern "C" fn root(context: *mut Context, _: *mut u8, input: *mut u8) -> u8 {
        // SAFETY: the caller pins the closure through this synchronous root.
        unsafe {
            let action = input.cast::<Action<'_>>().read();
            let chan = hirsel_core_channel_new(context, 4, scalar_u64_layout(), 0);
            let set = hirsel_core_host_shared_receive(context, chan.sender, 73, 0);
            assert_eq!(set.error, IoError::OK);
            action(context, set.value);
            hirsel_core_socket_drop(context, set.value);
            hirsel_core_sender_drop(chan.sender);
            hirsel_core_receiver_drop(context, chan.receiver);
        }
        0
    }

    let mut action = action;
    let mut call: Action<'_> = &mut action;
    // SAFETY: the root consumes the argument once and returns before action is dropped.
    unsafe {
        causes::task_start(&mut run.context).unwrap();
        assert_eq!(
            run_root(
                &raw mut *run.context,
                root,
                (&raw mut call).cast(),
                ptr::null_mut(),
                size_of::<Action<'_>>(),
                0,
                Default::default(),
            ),
            0
        );
    }
}

#[test]
fn blocked_partial_write_is_cut_before_peer_drains_and_sibling_keeps_sending() {
    let mut run = Run::new();
    let (key, mut peer) = pair(&mut run);
    let (other, mut sibling) = pair(&mut run);
    set_socket_option(
        run.files.sockets.fd(key),
        libc::SOL_SOCKET,
        libc::SO_SNDBUF,
        PAUSED_SOCKET_BUFFER,
    );
    let bytes: Vec<_> = (0..4 << 20).map(|i| (i % 239) as u8).collect();
    // SAFETY: both writers move into this set. The test retains both readers.
    with_set(&mut run, |context, set| unsafe {
        for (socket, name) in [(key, TARGET), (other, OTHER)] {
            assert_eq!(
                hirsel_core_host_shared_add_writer(context, set, socket | 2, name, 0).error,
                IoError::OK
            );
        }
        let send = |name, bytes: &[u8]| {
            hirsel_core_host_shared_send(context, set, name, &input(bytes), &input(&[]), 0)
        };
        let mut observe = |byte| {
            let sent = send(OTHER, &[byte]);
            assert_eq!((sent.error, sent.value), (IoError::OK, 1));
            let mut seen = [0];
            sibling.read_exact(&mut seen).unwrap();
            assert_eq!(seen, [byte]);
        };
        observe(7);
        let mut accepted = 0;
        loop {
            let sent = send(TARGET, &bytes[accepted..]);
            if sent.error.tag == 6 {
                break;
            }
            assert_eq!(sent.error, IoError::OK);
            assert!(sent.value > 0);
            accepted += sent.value as usize;
            assert!(accepted < bytes.len());
        }
        assert!(accepted > 0);
        observe(11);
        assert_eq!(
            hirsel_core_host_shared_abort_writer(context, set, TARGET, 0).error,
            IoError::OK
        );
        assert_eq!(send(TARGET, &bytes[accepted..]).error, MISSING);
        assert_eq!(
            hirsel_core_host_shared_abort_writer(context, set, TARGET, 0).error,
            MISSING
        );
        observe(19);
        // No thread can relieve backpressure until the abort has returned.
        let mut delivered = Vec::new();
        peer.read_to_end(&mut delivered).unwrap();
        assert_eq!(delivered.len(), accepted);
        assert_eq!(delivered, &bytes[..accepted]);
        assert_eq!(
            hirsel_core_host_shared_writable(context, set, 0).error.tag,
            6
        );
        observe(23);
    });
    run.release(key | 1);
    run.release(other | 1);
    assert!(run.files.sockets.is_empty());
}

#[test]
fn tls_abort_discards_sealed_output_and_unread_plaintext_without_an_alert() {
    for version in [&rustls::version::TLS13, &rustls::version::TLS12] {
        for abort in [false, true] {
            let mut run = Run::new();
            let mut config = certificate_for_versions(ALPHA, ALPHA_KEY, &[], &[version]);
            config.send_tls13_tickets = 0;
            let (port, peer) = serve(listener(), config, |mut server| {
                server_handshake(&mut server).unwrap();
                server.write_all(b"input").unwrap();
                server
            });
            let key = run.connect(port);
            let tls = run.upgrade(key, b"alpha.test", Some(CA), &[]).outcome;
            assert_eq!(tls.error, IoError::OK);
            let key = tls.value;
            let mut peer = peer.joined();
            let mut first = [0];
            let (got, n) = read_tls_law(&mut run, key, &mut first);
            assert_eq!((got.error, n, first), (IoError::OK, 1, [b'i']));

            // Seal against a completely full nonblocking descriptor. No TCP
            // timing assumptions: the real origin is writable throughout, so
            // even a single opportunistic flush on teardown is observable.
            let (mut full, _held) = std::os::unix::net::UnixStream::pair().unwrap();
            full.set_nonblocking(true).unwrap();
            let fill = vec![0; 65536];
            loop {
                match full.write(&fill) {
                    Ok(n) => assert_ne!(n, 0),
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                    Err(e) => panic!("{e}"),
                }
            }
            let stream = test_session(&mut run.files, key).unwrap();
            let sealed = stream.commit(full.as_raw_fd(), b"out", b"put").unwrap();
            assert_eq!((sealed.error, sealed.value), (IoError::OK, 6));
            assert!(stream.send(full.as_raw_fd(), None, &[], &[]).is_none());
            // SAFETY: the set owns the sole writer until the terminal call.
            with_set(&mut run, |context, set| unsafe {
                assert_eq!(
                    hirsel_core_host_shared_add_writer(context, set, key | 2, TARGET, 0).error,
                    IoError::OK
                );
                let close = if abort {
                    hirsel_core_host_shared_abort_writer
                } else {
                    hirsel_core_host_shared_remove_writer
                };
                assert_eq!(close(context, set, TARGET, 0).error, IoError::OK);
                assert_eq!(
                    hirsel_core_host_shared_commit(
                        context,
                        set,
                        TARGET,
                        &input(b"x"),
                        &input(&[]),
                        0
                    )
                    .error,
                    MISSING
                );
            });
            let mut rest = [0; 4];
            let (got, n) = read_tls_law(&mut run, key, &mut rest);
            if abort {
                let reset = IoError { tag: 5, code: 0 };
                assert_eq!((got.error, n), (reset, 0));
                // The socket shutdown must not be what stops a later TLS
                // callback from emitting an alert or a retained suffix.
                let (probe, mut witness) = std::os::unix::net::UnixStream::pair().unwrap();
                probe.set_nonblocking(true).unwrap();
                let stream = test_session(&mut run.files, key).unwrap();
                let fd = probe.as_raw_fd();
                assert_eq!(stream.send(fd, None, &[], &[]).unwrap().error, reset);
                assert_eq!(stream.commit(fd, b"x", &[]).unwrap().error, reset);
                stream.shutdown(fd);
                drop(probe);
                assert_eq!(witness.read(&mut [0]).unwrap(), 0);
            } else {
                assert_eq!((got.error, n, &rest), (IoError::OK, 4, b"nput"));
            }
            run.release(key | 1);
            let mut delivered = Vec::new();
            if abort {
                // Raw wire observation includes control records and even a
                // partial record that the peer's TLS decoder would hide.
                peer.sock.read_to_end(&mut delivered).unwrap();
                assert!(delivered.is_empty());
            } else {
                // rustls requires close_notify for clean EOF.
                peer.read_to_end(&mut delivered).unwrap();
                assert_eq!(delivered, b"output");
            }
        }
    }
}
