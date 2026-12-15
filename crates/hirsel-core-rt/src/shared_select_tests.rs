//! Host laws for selective shared receives: `shared_hints` names the members
//! a take would read, without reading, and `shared_take_selected` reads one member
//! alone. The peers' writes are the oracle for every byte taken.
use crate::shared_detach_tests::{run_in_task, scalar_u64_layout};
use hirsel_core_net::tcp_options::OPTION_UNSUPPORTED;
use hirsel_rt_host::{entry::*, net::*};
use hirsel_rt_kernel::{Context, channel::*, provider::*};
use std::{
    io::Write,
    net::{Shutdown, TcpListener, TcpStream},
    ptr,
    sync::mpsc,
    thread,
};

const NO_SPACE: IoError = IoError { tag: 14, code: 0 };
const TIMED_OUT: IoError = IoError { tag: 6, code: 0 };
const NOT_FOUND: IoError = IoError {
    tag: 8,
    code: libc::ENOENT as u32,
};
const UNSUPPORTED: IoError = IoError {
    tag: 8,
    code: OPTION_UNSUPPORTED,
};

fn pattern(len: usize, seed: u8) -> Vec<u8> {
    (0..len)
        .map(|i| (i as u8).wrapping_mul(37) ^ seed)
        .collect()
}

/// The names `shared_hints` reports with room for `room` of them, and whether
/// it says more were readable.
unsafe fn ready(context: *mut Context, sr: u64, room: usize) -> (IoError, u64, Vec<u64>) {
    let mut keys = vec![0u64; room];
    let mut list = Buffer {
        data: keys.as_mut_ptr().cast(),
        len: 0,
        capacity: room,
    };
    // SAFETY: a live set and a list carrier of `room` words.
    let got = unsafe { hirsel_core_host_shared_hints(context, sr, &mut list, 1) };
    assert!(list.len <= room);
    assert_eq!(list.len as u64, got.value);
    keys.truncate(list.len);
    (got.error, got.written, keys)
}

/// One selected take into `room` bytes: the error, then the bytes appended.
unsafe fn take_key(context: *mut Context, sr: u64, name: u64, room: usize) -> (IoError, Vec<u8>) {
    let mut bytes = vec![0u8; room];
    let mut buf = Buffer {
        data: bytes.as_mut_ptr(),
        len: 0,
        capacity: room,
    };
    // SAFETY: a live set and a byte carrier of `room` bytes.
    let got = unsafe { hirsel_core_host_shared_take_selected(context, sr, name, &mut buf, 2) };
    assert_eq!(got.written as usize, buf.len);
    if got.error == IoError::OK {
        assert_eq!(got.value, name);
    }
    bytes.truncate(buf.len);
    (got.error, bytes)
}

unsafe fn take(context: *mut Context, sr: u64) -> (IoError, u64, Vec<u8>) {
    let mut bytes = vec![0u8; 4096];
    let mut buf = Buffer {
        data: bytes.as_mut_ptr(),
        len: 0,
        capacity: bytes.len(),
    };
    // SAFETY: a live set and a byte carrier.
    let got = unsafe { hirsel_core_host_shared_take(context, sr, &mut buf, 3) };
    bytes.truncate(buf.len);
    (got.error, got.value, bytes)
}

/// Select `name` until it has given `len` bytes, parking on the note when
/// it has nothing now.
unsafe fn take_key_exact(
    context: *mut Context,
    sr: u64,
    receiver: *mut Channel,
    name: u64,
    len: usize,
) -> Vec<u8> {
    let mut got = Vec::new();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while got.len() < len {
        assert!(std::time::Instant::now() < deadline, "{name} gave {got:?}");
        // SAFETY: as for the callers.
        match unsafe { take_key(context, sr, name, len - got.len()) } {
            (IoError::OK, bytes) => {
                assert!(!bytes.is_empty(), "{name} ended early");
                got.extend(bytes);
            }
            (TIMED_OUT, bytes) => {
                assert!(bytes.is_empty());
                thread::sleep(std::time::Duration::from_millis(1));
                // A miss does not rearm: drain the FIFO path to TimedOut, which does.
                // SAFETY: as for the callers.
                if let (TIMED_OUT, _, _) = unsafe { take(context, sr) } {
                    let mut note = 0u64;
                    // SAFETY: a live receiver of `u64` notes.
                    unsafe { hirsel_core_receive(context, receiver, (&raw mut note).cast(), 4) };
                } else {
                    panic!("a FIFO take found bytes the law did not expect");
                }
            }
            (error, _) => panic!("selecting {name}: {error:?}"),
        }
    }
    got
}

unsafe extern "C" fn selective_root(context: *mut Context, _: *mut u8, _: *mut u8) -> u8 {
    // SAFETY: running inside a scheduled task with pinned `Files` and `OsProcess`.
    unsafe {
        let n = hirsel_core_entry_grant((*context).run, GrantKind::Net as u8, 0);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (a, b, c, plain) = (10u64, 20u64, 30u64, 40u64);
        let sent: Vec<Vec<u8>> = (0..3).map(|i| pattern(64, i as u8 + 1)).collect();
        let (go, wait) = mpsc::channel::<(usize, &'static [u8], bool)>();
        let (written, delivered) = mpsc::channel::<()>();
        let server_sent = sent.clone();
        let server = thread::spawn(move || {
            let mut peers: Vec<TcpStream> = (0..4).map(|_| listener.accept().unwrap().0).collect();
            for (peer, bytes) in peers.iter_mut().zip(&server_sent) {
                peer.write_all(bytes).unwrap();
            }
            written.send(()).unwrap();
            for (index, bytes, end) in wait {
                peers[index].write_all(bytes).unwrap();
                if end {
                    peers[index].shutdown(Shutdown::Write).unwrap();
                }
            }
        });

        let chan = hirsel_core_channel_new(context, 4, scalar_u64_layout(), 5);
        let sr = hirsel_core_host_shared_receive(context, chan.sender, 99, 6).value;
        let mut halves = Vec::new();
        for (index, name) in [a, b, c, plain].into_iter().enumerate() {
            let conn =
                hirsel_core_host_connect(context, n, 0, 0, 0x7f000001, port, 0, 0, 0, index as u64);
            assert_eq!(conn.error, IoError::OK);
            let split = hirsel_core_net_split(context, conn.value, 7);
            hirsel_core_socket_drop(context, split.written);
            halves.push((name, split.value));
        }
        // Members join queued, so the first reads need no readable edge.
        delivered.recv().unwrap();
        thread::sleep(std::time::Duration::from_millis(20));
        for &(name, half) in &halves[..3] {
            let added = hirsel_core_host_shared_add_credit(context, sr, half, name, 1 << 20, 8);
            assert_eq!(added.error, IoError::OK);
        }

        // No room refuses before anything is observed or read.
        assert_eq!(ready(context, sr, 0).0, NO_SPACE);
        assert_eq!(take_key(context, sr, a, 0), (NO_SPACE, vec![]));
        assert_eq!(take_key(context, sr, 77, 8), (NOT_FOUND, vec![]));

        // Members join queued, so every hint is known before a byte is read:
        // complete, distinct, in take order, and the same when asked again.
        assert_eq!(ready(context, sr, 8), (IoError::OK, 0, vec![a, b, c]));
        assert_eq!(ready(context, sr, 3), (IoError::OK, 0, vec![a, b, c]));
        // Too little room keeps the order and says that more were readable.
        assert_eq!(ready(context, sr, 2), (IoError::OK, 1, vec![a, b]));

        // The last of three is served first; nobody else is read.
        let head = take_key_exact(context, sr, chan.receiver, c, 16);
        assert_eq!(head, sent[2][..16]);
        let hints = ready(context, sr, 8);
        assert_eq!(hints.1, 0);
        assert_eq!(hints.2.iter().filter(|&&k| k == c).count(), 1);

        // A member without credit is not named and is never read, and no
        // peer is read in its place.
        assert_eq!(
            hirsel_core_host_shared_credit(context, sr, b, 0, 9).error,
            IoError::OK
        );
        assert!(!ready(context, sr, 8).2.contains(&b));
        assert_eq!(take_key(context, sr, b, 64), (TIMED_OUT, vec![]));

        // Credit bounds a selected take: it stops at three bytes and pauses.
        assert_eq!(
            hirsel_core_host_shared_credit(context, sr, c, 3, 10).error,
            IoError::OK
        );
        assert_eq!(
            take_key_exact(context, sr, chan.receiver, c, 3),
            sent[2][16..19]
        );
        assert!(!ready(context, sr, 8).2.contains(&c));
        assert_eq!(take_key(context, sr, c, 64), (TIMED_OUT, vec![]));

        // FIFO takes still deliver every remaining byte of a, in order.
        let mut fifo = Vec::new();
        while fifo.len() < 64 {
            match take(context, sr) {
                (IoError::OK, key, bytes) => {
                    assert_eq!(key, a, "only a has credit and bytes");
                    fifo.extend(bytes);
                }
                (TIMED_OUT, _, _) => {
                    let mut note = 0u64;
                    hirsel_core_receive(context, chan.receiver, (&raw mut note).cast(), 11);
                    assert_eq!(note, 99);
                }
                (error, _, _) => panic!("{error:?}"),
            }
        }
        assert_eq!(fifo, sent[0]);

        // Restored credit resumes the paused members, and a park after the
        // FIFO path found nothing is woken by a byte for a selected member.
        assert_eq!(
            hirsel_core_host_shared_credit(context, sr, b, 1 << 20, 12).error,
            IoError::OK
        );
        assert_eq!(
            hirsel_core_host_shared_credit(context, sr, c, 1 << 20, 13).error,
            IoError::OK
        );
        assert_eq!(take_key_exact(context, sr, chan.receiver, b, 64), sent[1]);
        assert_eq!(
            take_key_exact(context, sr, chan.receiver, c, 45),
            sent[2][19..]
        );
        go.send((0, b"tail", true)).unwrap();
        assert_eq!(take_key_exact(context, sr, chan.receiver, a, 4), b"tail");

        // The end is delivered once, then the member gives nothing more.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            assert!(std::time::Instant::now() < deadline);
            match take_key(context, sr, a, 8) {
                (IoError::OK, bytes) if bytes.is_empty() => break,
                (TIMED_OUT, _) => {
                    let _ = take(context, sr);
                    thread::sleep(std::time::Duration::from_millis(1));
                }
                other => panic!("{other:?}"),
            }
        }
        assert_eq!(take_key(context, sr, a, 8), (TIMED_OUT, vec![]));
        assert!(!ready(context, sr, 8).2.contains(&a));

        // A removed name is stale: refused, and never another member's bytes.
        assert_eq!(
            hirsel_core_host_shared_remove(context, sr, a, 14).error,
            IoError::OK
        );
        assert_eq!(take_key(context, sr, a, 8), (NOT_FOUND, vec![]));
        assert!(!ready(context, sr, 8).2.contains(&a));

        // A member without credit control can run ahead of takes on some
        // backends, so a set holding one refuses both operations.
        let (_, plain_half) = halves[3];
        assert_eq!(
            hirsel_core_host_shared_add(context, sr, plain_half, plain, 15).error,
            IoError::OK
        );
        assert_eq!(ready(context, sr, 8).0, UNSUPPORTED);
        assert_eq!(take_key(context, sr, b, 8).0, UNSUPPORTED);
        assert_eq!(
            hirsel_core_host_shared_remove(context, sr, plain, 16).error,
            IoError::OK
        );
        assert_eq!(ready(context, sr, 8).0, IoError::OK);

        drop(go);
        hirsel_core_socket_drop(context, sr);
        hirsel_core_sender_drop(chan.sender);
        hirsel_core_receiver_drop(context, chan.receiver);
        server.join().unwrap();
        0
    }
}

#[test]
fn selective_receive_host_law() {
    run_in_task(selective_root, ptr::null_mut());
}
