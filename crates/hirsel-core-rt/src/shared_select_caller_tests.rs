//! Caller-level host laws for selective shared receives:
//!
//! 1. Verifies raw host-key reuse after remove and re-add: reusing a raw `u64`
//!    key allows a stale discovered key to read a replacement socket, whereas a
//!    monotonic caller key registry rejects the stale key with `ENOENT` and
//!    leaves every replacement byte intact.
//! 2. Exercises generic service-class priority, anti-starvation round budgets,
//!    and the `shared_writable -> recheck shared_hints` park-rearm protocol
//!    over loopback TCP sockets through `hirsel_core_host_shared_hints` and
//!    `hirsel_core_host_shared_take_selected`.
use crate::shared_detach_tests::{run_in_task, scalar_u64_layout};
use hirsel_rt_host::{entry::*, net::*};
use hirsel_rt_kernel::{Context, channel::*, provider::*};
use std::{
    collections::HashMap,
    io::Write,
    net::{Shutdown, TcpListener, TcpStream},
    ptr,
    sync::{Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};

static LAST_ERR: Mutex<Option<String>> = Mutex::new(None);

fn record_err(msg: String) {
    *LAST_ERR.lock().unwrap() = Some(msg);
}

const NO_SPACE: IoError = IoError { tag: 14, code: 0 };
const TIMED_OUT: IoError = IoError { tag: 6, code: 0 };
const NOT_FOUND: IoError = IoError {
    tag: 8,
    code: libc::ENOENT as u32,
};

macro_rules! check_eq {
    ($left:expr, $right:expr $(, $($arg:tt)+)?) => {{
        let l = &$left;
        let r = &$right;
        if l != r {
            let mut msg = format!("CHECK_EQ FAILED at {}:{} left={l:?} right={r:?}", file!(), line!());
            $(msg.push_str(&format!(" ({})", format!($($arg)+)));)?
            record_err(msg);
            return 0;
        }
    }};
}

macro_rules! check {
    ($cond:expr $(, $($arg:tt)+)?) => {{
        if !$cond {
            let mut msg = format!("CHECK FAILED at {}:{}", file!(), line!());
            $(msg.push_str(&format!(" ({})", format!($($arg)+)));)?
            record_err(msg);
            return 0;
        }
    }};
}

unsafe fn host_hints(context: *mut Context, sr: u64, room: usize) -> (IoError, bool, Vec<u64>) {
    let mut keys = vec![0u64; room];
    let mut list = Buffer {
        data: keys.as_mut_ptr().cast(),
        len: 0,
        capacity: room,
    };
    // SAFETY: live set and caller-owned u64 list carrier of `room` elements.
    let got = unsafe { hirsel_core_host_shared_hints(context, sr, &mut list, 101) };
    assert!(list.len <= room);
    assert_eq!(list.len as u64, got.value);
    keys.truncate(list.len);
    (got.error, got.written != 0, keys)
}

unsafe fn host_take_selected(
    context: *mut Context,
    sr: u64,
    host_key: u64,
    room: usize,
) -> (IoError, Vec<u8>) {
    let mut bytes = vec![0u8; room];
    let mut buf = Buffer {
        data: bytes.as_mut_ptr(),
        len: 0,
        capacity: room,
    };
    // SAFETY: live set and caller-owned byte carrier of `room` bytes.
    let got =
        unsafe { hirsel_core_host_shared_take_selected(context, sr, host_key, &mut buf, 102) };
    assert_eq!(got.written as usize, buf.len);
    bytes.truncate(buf.len);
    (got.error, bytes)
}

unsafe fn host_writable(context: *mut Context, sr: u64) -> (IoError, u64) {
    // SAFETY: live set.
    let got = unsafe { hirsel_core_host_shared_writable(context, sr, 103) };
    (got.error, got.value)
}

unsafe fn connect_read_half(context: *mut Context, n: u64, port: u16, site: u64) -> u64 {
    // SAFETY: running inside scheduled task with Net grant.
    unsafe {
        let conn = hirsel_core_host_connect(context, n, 0, 0, 0x7f000001, port, 0, 0, 0, site);
        assert_eq!(conn.error, IoError::OK);
        let split = hirsel_core_net_split(context, conn.value, site + 1);
        hirsel_core_socket_drop(context, split.written);
        split.value
    }
}

/// Proves raw host-key reuse reads a replacement socket while monotonic caller
/// keys reject stale selection with `ENOENT` and leave replacement bytes intact.
unsafe extern "C" fn key_reuse_audit_root(context: *mut Context, _: *mut u8, _: *mut u8) -> u8 {
    // SAFETY: running inside a scheduled task with pinned `Files` and `OsProcess`.
    unsafe {
        let n = hirsel_core_entry_grant((*context).run, GrantKind::Net as u8, 0);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (tx, rx) = mpsc::channel::<(usize, &'static [u8])>();
        let server = thread::spawn(move || {
            let mut peers: Vec<TcpStream> = (0..4).map(|_| listener.accept().unwrap().0).collect();
            for (idx, payload) in rx {
                peers[idx].write_all(payload).unwrap();
            }
        });

        let chan = hirsel_core_channel_new(context, 4, scalar_u64_layout(), 10);
        let sr = hirsel_core_host_shared_receive(context, chan.sender, 77, 11).value;
        let h0 = connect_read_half(context, n, port, 20);
        let h1 = connect_read_half(context, n, port, 22);
        let h2 = connect_read_half(context, n, port, 24);
        let h3 = connect_read_half(context, n, port, 26);

        // --- Part A: Direct raw host-key reuse reads the replacement socket ---
        const REUSED_RAW_KEY: u64 = 42;
        assert_eq!(
            hirsel_core_host_shared_add_credit(context, sr, h0, REUSED_RAW_KEY, 1024, 30).error,
            IoError::OK
        );
        let (err, overflow, discovered_raw) = host_hints(context, sr, 4);
        assert_eq!((err, overflow), (IoError::OK, false));
        assert_eq!(discovered_raw, vec![REUSED_RAW_KEY]);

        // Close/remove old socket and register a NEW socket reusing raw key 42.
        assert_eq!(
            hirsel_core_host_shared_remove(context, sr, REUSED_RAW_KEY, 31).error,
            IoError::OK
        );
        tx.send((1, b"NEW_RAW_SOCKET")).unwrap();
        thread::sleep(Duration::from_millis(20));
        assert_eq!(
            hirsel_core_host_shared_add_credit(context, sr, h1, REUSED_RAW_KEY, 1024, 32).error,
            IoError::OK
        );

        // Using the STALE discovered key 42 reads bytes from the NEW socket h1!
        let (stale_raw_err, stale_raw_bytes) =
            host_take_selected(context, sr, discovered_raw[0], 64);
        assert_eq!(stale_raw_err, IoError::OK);
        assert_eq!(
            stale_raw_bytes, b"NEW_RAW_SOCKET",
            "host ABI looks up raw name without generation history; callers MUST mint monotonic keys"
        );
        assert_eq!(
            hirsel_core_host_shared_remove(context, sr, REUSED_RAW_KEY, 33).error,
            IoError::OK
        );

        // --- Part B: Monotonic caller key registry blocks stale selection ---
        let mut next_host_key: u64 = 1000;
        let mut logical_to_host: HashMap<u64, u64> = HashMap::new();

        // Register logical_id = 42 -> mints monotonic host_key 1000.
        let old_host_key = next_host_key;
        next_host_key += 1;
        logical_to_host.insert(42, old_host_key);
        assert_eq!(
            hirsel_core_host_shared_add_credit(context, sr, h2, old_host_key, 1024, 34).error,
            IoError::OK
        );
        let (err, overflow, discovered_old) = host_hints(context, sr, 4);
        assert_eq!((err, overflow), (IoError::OK, false));
        assert_eq!(discovered_old, vec![old_host_key]);

        // Remove logical_id = 42 (retiring host_key 1000 forever) and re-register
        // a brand-new socket under logical_id = 42 -> mints monotonic host_key 1001.
        assert_eq!(
            hirsel_core_host_shared_remove(context, sr, old_host_key, 35).error,
            IoError::OK
        );
        let new_host_key = next_host_key;
        logical_to_host.insert(42, new_host_key);
        tx.send((3, b"PROTECTED_NEW")).unwrap();
        thread::sleep(Duration::from_millis(20));
        assert_eq!(
            hirsel_core_host_shared_add_credit(context, sr, h3, new_host_key, 1024, 36).error,
            IoError::OK
        );

        // Selecting the stale discovered host_key (1000) is REFUSED with ENOENT
        // and reads 0 bytes from the replacement socket (1001).
        assert_eq!(
            host_take_selected(context, sr, discovered_old[0], 64),
            (NOT_FOUND, vec![])
        );
        // The replacement socket retains 100% of its bytes intact under 1001.
        assert_eq!(
            host_take_selected(context, sr, logical_to_host[&42], 64),
            (IoError::OK, b"PROTECTED_NEW".to_vec())
        );

        drop(tx);
        hirsel_core_socket_drop(context, sr);
        hirsel_core_sender_drop(chan.sender);
        hirsel_core_receiver_drop(context, chan.receiver);
        server.join().unwrap();
        0
    }
}

/// Exercises generic service-class priority + anti-starvation round budgets and
/// the `shared_writable -> recheck shared_hints` park-rearm protocol over
/// loopback TCP sockets.
unsafe extern "C" fn service_class_and_rearm_root(
    context: *mut Context,
    _: *mut u8,
    _: *mut u8,
) -> u8 {
    // SAFETY: running inside a scheduled task with pinned `Files` and `OsProcess`.
    unsafe {
        let n = hirsel_core_entry_grant((*context).run, GrantKind::Net as u8, 0);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (tx, rx) = mpsc::channel::<(usize, &'static [u8], bool)>();
        let (sent_init_tx, sent_init_rx) = mpsc::channel::<()>();
        let server = thread::spawn(move || {
            let mut peers: Vec<TcpStream> = (0..3).map(|_| listener.accept().unwrap().0).collect();
            // Bulk A (0), Bulk B (1), Control C (2) all start with 48 bytes.
            peers[0].write_all(&[b'A'; 48]).unwrap();
            peers[1].write_all(&[b'B'; 48]).unwrap();
            peers[2].write_all(&[b'C'; 48]).unwrap();
            sent_init_tx.send(()).unwrap();
            for (idx, payload, fin) in rx {
                if !payload.is_empty() {
                    peers[idx].write_all(payload).unwrap();
                }
                if fin {
                    peers[idx].shutdown(Shutdown::Write).unwrap();
                }
            }
        });

        let chan = hirsel_core_channel_new(context, 8, scalar_u64_layout(), 40);
        let sr = hirsel_core_host_shared_receive(context, chan.sender, 88, 41).value;
        let ha = connect_read_half(context, n, port, 50);
        let hb = connect_read_half(context, n, port, 52);
        let hc = connect_read_half(context, n, port, 54);
        sent_init_rx.recv().unwrap();
        thread::sleep(Duration::from_millis(20));

        // Monotonic host keys: 1 = Bulk A (class 1), 2 = Bulk B (class 1), 3 = Control C (class 0).
        let (hk_a, hk_b, hk_c) = (1u64, 2u64, 3u64);
        for hk in [hk_a, hk_b, hk_c] {
            let half = match hk {
                1 => ha,
                2 => hb,
                _ => hc,
            };
            check_eq!(
                hirsel_core_host_shared_add_credit(context, sr, half, hk, 4096, 60 + hk).error,
                IoError::OK
            );
        }

        // Zero room refuses before observation; room 2 reports overflow = true.
        check_eq!(host_hints(context, sr, 0).0, NO_SPACE);
        check_eq!(
            host_hints(context, sr, 2),
            (IoError::OK, true, vec![hk_a, hk_b])
        );
        check_eq!(
            host_hints(context, sr, 3),
            (IoError::OK, false, vec![hk_a, hk_b, hk_c])
        );

        // Service-class DRR budgets: Class 0 (Control) = 32B (16B/step), Class 1 (Bulk) = 32B (16B/step).
        let class_of = |hk: u64| -> usize { if hk == hk_c { 0 } else { 1 } };
        let budget = [32usize, 32usize];
        let mut remaining = budget;
        let mut taken_order: Vec<(u64, usize)> = Vec::new();
        let mut bytes_by_member = [0usize; 4];

        let deadline = Instant::now() + Duration::from_secs(10);
        while bytes_by_member[1] < 48 || bytes_by_member[2] < 48 || bytes_by_member[3] < 48 {
            check!(Instant::now() < deadline, "stalled: {bytes_by_member:?}");
            let (err, overflow, hints) = host_hints(context, sr, 8);
            check_eq!((err, overflow), (IoError::OK, false));
            if hints.is_empty() {
                // Rearm via shared_writable -> recheck shared_hints before parking.
                check_eq!(host_writable(context, sr), (TIMED_OUT, 0));
                let (_, _, recheck) = host_hints(context, sr, 8);
                if recheck.is_empty() {
                    let mut note = 0u64;
                    hirsel_core_receive(context, chan.receiver, (&raw mut note).cast(), 70);
                    check_eq!(note, 88);
                }
                continue;
            }
            // Pick highest-priority class with remaining round budget (FIFO within class).
            let mut chosen = hints
                .iter()
                .copied()
                .filter(|&hk| remaining[class_of(hk)] > 0)
                .min_by_key(|&hk| class_of(hk));
            if chosen.is_none() {
                remaining = budget;
                chosen = hints.iter().copied().min_by_key(|&hk| class_of(hk));
            }
            let hk = chosen.unwrap();
            let step_cap = 16usize.min(remaining[class_of(hk)]);
            let (take_err, data) = host_take_selected(context, sr, hk, step_cap);
            match take_err {
                IoError::OK => {
                    check!(!data.is_empty());
                    remaining[class_of(hk)] = remaining[class_of(hk)].saturating_sub(data.len());
                    bytes_by_member[hk as usize] += data.len();
                    taken_order.push((hk, data.len()));
                }
                TIMED_OUT => {}
                other => {
                    record_err(format!("unexpected take error: {other:?}"));
                    return 0;
                }
            }
        }

        // Verify ABC hot-head preemption AND anti-starvation:
        // Round 1: C takes 16B, C takes 16B (Control 32B spent), then Bulk A (16B), Bulk B (16B)
        // BEFORE Control C takes its remaining 16B in Round 2!
        check_eq!(
            &taken_order[..4],
            &[(hk_c, 16), (hk_c, 16), (hk_a, 16), (hk_b, 16)],
            "expected Control preemption followed by Bulk anti-starvation: {taken_order:?}"
        );
        check_eq!(
            taken_order[4],
            (hk_c, 16),
            "Control preempts again in Round 2"
        );

        // Drain speculative dry hints so the ready list is genuinely empty.
        for hk in [hk_a, hk_b, hk_c] {
            let _ = host_take_selected(context, sr, hk, 16);
        }
        check_eq!(host_hints(context, sr, 8), (IoError::OK, false, vec![]));

        // Pause Bulk A (credit 0) and send data on A + late wake + FIN on C:
        // A must stay hidden (no busy loop) while C wakes cleanly after
        // `shared_writable -> TimedOut` + post-rearm `shared_hints` recheck.
        check_eq!(
            hirsel_core_host_shared_credit(context, sr, hk_a, 0, 71).error,
            IoError::OK
        );
        // Drain any stale note already queued on channel from earlier turns.
        let mut stale_note = 0u64;
        while hirsel_core_try_receive(chan.receiver, (&raw mut stale_note).cast()) == 0 {}

        // Rearm via `shared_writable -> TimedOut` (without calling FIFO `shared_take`).
        check_eq!(host_writable(context, sr), (TIMED_OUT, 0));
        check_eq!(host_hints(context, sr, 8), (IoError::OK, false, vec![]));

        // Peer sends unread bytes to paused A (must not wake/appear) and a late byte + FIN to C.
        tx.send((0, b"PAUSED_A", false)).unwrap();
        tx.send((2, b"WAKE", true)).unwrap();

        let mut note = 0u64;
        hirsel_core_receive(context, chan.receiver, (&raw mut note).cast(), 73);
        check_eq!(note, 88);

        let mut got_c = Vec::new();
        let mut got_c_eof = false;
        let deadline = Instant::now() + Duration::from_secs(10);
        while !got_c_eof {
            check!(
                Instant::now() < deadline,
                "eof loop stalled got_c={got_c:?}"
            );
            let (_, _, hints) = host_hints(context, sr, 8);
            check!(
                !hints.contains(&hk_a),
                "paused member A must never be hinted: {hints:?}"
            );
            if hints.is_empty() {
                check_eq!(host_writable(context, sr), (TIMED_OUT, 0));
                let (_, _, recheck) = host_hints(context, sr, 8);
                if recheck.is_empty() {
                    let mut wake_note = 0u64;
                    hirsel_core_receive(context, chan.receiver, (&raw mut wake_note).cast(), 75);
                    check_eq!(wake_note, 88);
                }
                continue;
            }
            // Service in priority order (Control C before Bulk B); any stale dry
            // speculative hint on B returns TimedOut and dequeues B cleanly.
            let target = if hints.contains(&hk_c) {
                hk_c
            } else {
                hints[0]
            };
            match host_take_selected(context, sr, target, 16) {
                (IoError::OK, bytes) if target == hk_c && bytes.is_empty() => got_c_eof = true,
                (IoError::OK, bytes) if target == hk_c => got_c.extend(bytes),
                (IoError::OK, bytes) => {
                    record_err(format!(
                        "unexpected bytes on non-C member {target}: {bytes:?}"
                    ));
                    return 0;
                }
                (TIMED_OUT, _) => {}
                other => {
                    record_err(format!("unexpected take error on {target}: {other:?}"));
                    return 0;
                }
            }
        }
        check_eq!(got_c, b"WAKE");
        check_eq!(
            host_take_selected(context, sr, hk_c, 16),
            (TIMED_OUT, vec![])
        );
        // Resuming A delivers its preserved bytes in stream order.
        check_eq!(
            hirsel_core_host_shared_credit(context, sr, hk_a, 64, 74).error,
            IoError::OK
        );
        let mut got_a = Vec::new();
        let deadline_a = Instant::now() + Duration::from_secs(10);
        while got_a.len() < b"PAUSED_A".len() {
            check!(Instant::now() < deadline_a, "got_a={got_a:?}");
            match host_take_selected(context, sr, hk_a, 64) {
                (IoError::OK, bytes) => {
                    check!(!bytes.is_empty());
                    got_a.extend(bytes);
                }
                (TIMED_OUT, _) => {
                    check_eq!(host_writable(context, sr), (TIMED_OUT, 0));
                    let (_, _, recheck) = host_hints(context, sr, 8);
                    if recheck.is_empty() {
                        let mut wake_note = 0u64;
                        hirsel_core_receive(
                            context,
                            chan.receiver,
                            (&raw mut wake_note).cast(),
                            76,
                        );
                        check_eq!(wake_note, 88);
                    }
                }
                other => {
                    record_err(format!("unexpected a error: {other:?}"));
                    return 0;
                }
            }
        }
        check_eq!(got_a, b"PAUSED_A");

        drop(tx);
        hirsel_core_socket_drop(context, sr);
        hirsel_core_sender_drop(chan.sender);
        hirsel_core_receiver_drop(context, chan.receiver);
        server.join().unwrap();
        0
    }
}

#[test]
fn raw_host_key_reuse_reads_replacement_socket_while_monotonic_keys_block_it() {
    run_in_task(key_reuse_audit_root, ptr::null_mut());
}

#[test]
fn service_class_hot_head_anti_starvation_and_park_rearm_law() {
    *LAST_ERR.lock().unwrap() = None;
    run_in_task(service_class_and_rearm_root, ptr::null_mut());
    if let Some(msg) = LAST_ERR.lock().unwrap().take() {
        panic!("{msg}");
    }
}
