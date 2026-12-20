use super::{
    CLIENT_OWNER, READER_AND_CLIENT, ReaderGate, SHARED_OWNER, TWO_CLIENTS, TwoClients, cross_desc,
    entry, make_shared_bytes, read_bytes_stamp, run_root_fn, signal_ready,
};
use crate::{
    Context,
    posted::{
        hirsel_core_posted_new, hirsel_core_posted_publish, hirsel_core_posted_publisher_drop,
        hirsel_core_posted_read, hirsel_core_posted_read_if_newer, hirsel_core_posted_reader,
        hirsel_core_posted_reader_drop,
    },
    shared::{hirsel_core_shared_release, hirsel_core_shared_share},
    tasks::hirsel_core_join,
    units_lang::{
        ClientH, hirsel_core_client_drop, hirsel_core_conn_client, hirsel_core_conn_new,
        hirsel_core_conn_receive, hirsel_core_conn_send, hirsel_core_inbox_drop,
        hirsel_core_spawn_unit,
    },
};
use std::{
    ptr,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
    time::{Duration, Instant},
};

static W1_DONE: AtomicBool = AtomicBool::new(false);
const W1_PAYLOAD: usize = 128;
const W1_UPDATES: u64 = 128;

unsafe extern "C" fn w1_a_reader(c: *mut Context, out: *mut u8, input: *mut u8) -> u8 {
    // SAFETY: `input` carries setup client to send `(heads_client, bell_client)`.
    unsafe {
        let setup_ch = input.cast::<*mut ClientH>().read();
        let (sh, u32d) = (cross_desc(8, &SHARED_OWNER), cross_desc(4, &[]));
        let heads = hirsel_core_conn_new(c, 1, 0, &sh, 8, 0);
        let bell = hirsel_core_conn_new(c, 1, 0, &u32d, 4, 0);
        let mut pair = TwoClients {
            a: heads.client,
            b: bell.client,
        };
        assert_eq!(
            hirsel_core_conn_send(c, setup_ch, (&raw mut pair).cast(), 0, true).outcome,
            0
        );
        hirsel_core_client_drop(c, setup_ch);

        let (mut got, mut last, mut iter) = (0u64, 0u64, 0u64);
        loop {
            let mut slot = 0u32;
            let _ = hirsel_core_conn_receive(c, bell.inbox, (&raw mut slot).cast(), 0, false);
            let mut node: *mut u8 = ptr::null_mut();
            let code = hirsel_core_conn_receive(c, heads.inbox, (&raw mut node).cast(), 0, false)
                .code_and_requested
                & 0xff;
            if code == 0 {
                let s = read_bytes_stamp(node);
                assert!(s >= last);
                last = s;
                hirsel_core_shared_release(c, node);
                got += 1;
            } else if code == 1 {
                break;
            } else if W1_DONE.load(Ordering::Acquire) {
                let mut fnode: *mut u8 = ptr::null_mut();
                if (hirsel_core_conn_receive(c, heads.inbox, (&raw mut fnode).cast(), 0, false)
                    .code_and_requested
                    & 0xff)
                    == 0
                {
                    hirsel_core_shared_release(c, fnode);
                    got += 1;
                }
                break;
            }
            iter += 1;
            if iter % 64 == 0 {
                crate::tasks::checkpoint();
            }
        }
        hirsel_core_inbox_drop(c, heads.inbox);
        hirsel_core_inbox_drop(c, bell.inbox);
        out.cast::<u64>().write(got);
        0
    }
}

unsafe extern "C" fn w1_a_writer(c: *mut Context, _out: *mut u8, _input: *mut u8) -> u8 {
    // SAFETY: root task on 2-worker pool.
    unsafe {
        let before = (*c).available();
        let setup = hirsel_core_conn_new(c, 1, 0, &cross_desc(16, &TWO_CLIENTS), 16, 0);
        let ent = entry(
            w1_a_reader,
            cross_desc(8, &CLIENT_OWNER),
            cross_desc(8, &[]),
        );
        let mut init = setup.client;
        let sp = hirsel_core_spawn_unit(c, 0, 1 << 20, (&raw mut init).cast(), &ent, 0);
        let mut pair = TwoClients {
            a: ptr::null_mut(),
            b: ptr::null_mut(),
        };
        assert_eq!(
            hirsel_core_conn_receive(c, setup.inbox, (&raw mut pair).cast(), 0, true)
                .code_and_requested
                & 0xff,
            0
        );
        hirsel_core_inbox_drop(c, setup.inbox);

        let mut pending: Option<*mut u8> = None;
        for seq in 1..=W1_UPDATES {
            let mut head = make_shared_bytes(c, W1_PAYLOAD, seq);
            if let Some(old) = pending.take() {
                hirsel_core_shared_release(c, old);
            }
            let sent = hirsel_core_conn_send(c, pair.a, (&raw mut head).cast(), 0, false);
            if sent.outcome == 2 {
                pending = Some(head);
            }
            let mut slot = 1u32;
            let _ = hirsel_core_conn_send(c, pair.b, (&raw mut slot).cast(), 0, false);
            if seq % 64 == 0 {
                crate::units_lang::pump(crate::units_lang::unit());
            }
        }
        if let Some(old) = pending.take() {
            hirsel_core_shared_release(c, old);
        }
        W1_DONE.store(true, Ordering::Release);
        hirsel_core_client_drop(c, pair.a);
        hirsel_core_client_drop(c, pair.b);

        let mut got = 0u64;
        assert_eq!(
            hirsel_core_join(c, sp.task, (&raw mut got).cast(), 0).status,
            0
        );
        crate::units_lang::pump(crate::units_lang::unit());
        assert_eq!((*c).available(), before, "W1 Baseline A leaked bytes");
        0
    }
}

unsafe extern "C" fn w1_c_reader(c: *mut Context, out: *mut u8, input: *mut u8) -> u8 {
    // SAFETY: `input` holds `ReaderGate`.
    unsafe {
        let inp = input.cast::<ReaderGate>().read();
        signal_ready(c, inp.gate);
        let (mut last_ver, mut got, mut iter) = (0u64, 0u64, 0u64);
        while !W1_DONE.load(Ordering::Acquire) {
            let snap = hirsel_core_posted_read_if_newer(inp.reader, last_ver);
            if snap.version != 0 {
                assert!(snap.version > last_ver && read_bytes_stamp(snap.node) >= 1);
                last_ver = snap.version;
                hirsel_core_shared_release(c, snap.node);
                got += 1;
            }
            iter += 1;
            if iter % 64 == 0 {
                crate::tasks::checkpoint();
            }
        }
        let f = hirsel_core_posted_read(inp.reader);
        assert!(f.version >= last_ver);
        assert_eq!(f.version, W1_UPDATES + 1);
        hirsel_core_shared_release(c, f.node);
        hirsel_core_posted_reader_drop(c, inp.reader);
        out.cast::<u64>().write(got);
        0
    }
}

unsafe extern "C" fn w1_c_writer(c: *mut Context, _out: *mut u8, _input: *mut u8) -> u8 {
    // SAFETY: root task on 2-worker pool.
    unsafe {
        let before = (*c).available();
        let reg = hirsel_core_posted_new(c, make_shared_bytes(c, W1_PAYLOAD, 1));
        let gate = hirsel_core_conn_new(c, 1, 0, &cross_desc(8, &[]), 8, 0);
        let ent = entry(
            w1_c_reader,
            cross_desc(16, &READER_AND_CLIENT),
            cross_desc(8, &[]),
        );
        let mut inp = ReaderGate {
            reader: reg.reader,
            gate: gate.client,
        };
        let sp = hirsel_core_spawn_unit(c, 0, 1 << 20, (&raw mut inp).cast(), &ent, 0);
        let mut ready = 0u64;
        assert_eq!(
            hirsel_core_conn_receive(c, gate.inbox, (&raw mut ready).cast(), 0, true)
                .code_and_requested
                & 0xff,
            0
        );
        hirsel_core_inbox_drop(c, gate.inbox);

        for seq in 2..=W1_UPDATES + 1 {
            let node = make_shared_bytes(c, W1_PAYLOAD, seq);
            assert_eq!(hirsel_core_posted_publish(c, reg.publisher, node), seq);
            if seq % 64 == 0 {
                crate::units_lang::pump(crate::units_lang::unit());
            }
        }
        W1_DONE.store(true, Ordering::Release);
        hirsel_core_posted_publisher_drop(c, reg.publisher);

        let mut got = 0u64;
        assert_eq!(
            hirsel_core_join(c, sp.task, (&raw mut got).cast(), 0).status,
            0
        );
        crate::units_lang::pump(crate::units_lang::unit());
        assert_eq!((*c).available(), before, "W1 Baseline C leaked bytes");
        0
    }
}

pub(super) fn run_w1(contender_c: bool) {
    W1_DONE.store(false, Ordering::SeqCst);
    let body = if contender_c {
        w1_c_writer
    } else {
        w1_a_writer
    };
    assert_eq!(
        crate::units::launch(1, 2, 0, 0, &|| run_root_fn(64 << 20, body)),
        0
    );
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum W2Mode {
    PostedIfNewer,
    PostedRead,
    OwnerUnit,
}

static W2_STOP: AtomicBool = AtomicBool::new(false);
static W2_MODE: AtomicUsize = AtomicUsize::new(0);
const READERS: usize = 2;
const DURATION: Duration = Duration::from_millis(15);
const W2_BATCH: u64 = 128;

unsafe extern "C" fn w2_posted_reader(c: *mut Context, out: *mut u8, input: *mut u8) -> u8 {
    // SAFETY: `input` holds `ReaderGate`.
    unsafe {
        let inp = input.cast::<ReaderGate>().read();
        let mode = W2_MODE.load(Ordering::Relaxed);
        signal_ready(c, inp.gate);
        let (mut last_ver, mut ops, mut batches) = (0u64, 0u64, 0u64);
        if mode == W2Mode::PostedIfNewer as usize {
            let init = hirsel_core_posted_read(inp.reader);
            last_ver = init.version;
            hirsel_core_shared_release(c, init.node);
            while !W2_STOP.load(Ordering::Acquire) {
                for _ in 0..W2_BATCH {
                    let snap = hirsel_core_posted_read_if_newer(inp.reader, last_ver);
                    if snap.version != 0 {
                        assert!(snap.version > last_ver);
                        assert_eq!(read_bytes_stamp(snap.node), snap.version);
                        last_ver = snap.version;
                        hirsel_core_shared_release(c, snap.node);
                    }
                }
                ops += W2_BATCH;
                batches += 1;
                if batches % 1024 == 0 {
                    crate::tasks::checkpoint();
                }
            }
        } else {
            while !W2_STOP.load(Ordering::Acquire) {
                let snap = hirsel_core_posted_read(inp.reader);
                assert!(snap.version >= last_ver);
                last_ver = snap.version;
                assert_eq!(read_bytes_stamp(snap.node), snap.version);
                hirsel_core_shared_release(c, snap.node);
                ops += 1;
                if ops % 2048 == 0 {
                    crate::tasks::checkpoint();
                }
            }
        }
        hirsel_core_posted_reader_drop(c, inp.reader);
        out.cast::<u64>().write(ops);
        0
    }
}

unsafe extern "C" fn w2_posted_writer(c: *mut Context, _out: *mut u8, _input: *mut u8) -> u8 {
    // SAFETY: root task on (N+1)-worker pool.
    unsafe {
        let before = (*c).available();
        let reg = hirsel_core_posted_new(c, make_shared_bytes(c, 65_536, 1));
        let gate = hirsel_core_conn_new(c, READERS as u64, 0, &cross_desc(8, &[]), 8, 0);
        let ent = entry(
            w2_posted_reader,
            cross_desc(16, &READER_AND_CLIENT),
            cross_desc(8, &[]),
        );
        let mut helpers = Vec::with_capacity(READERS);
        for _ in 0..READERS {
            let mut inp = ReaderGate {
                reader: hirsel_core_posted_reader(reg.reader),
                gate: hirsel_core_conn_client(gate.client),
            };
            helpers
                .push(hirsel_core_spawn_unit(c, 0, 1 << 20, (&raw mut inp).cast(), &ent, 0).task);
        }
        hirsel_core_client_drop(c, gate.client);
        hirsel_core_posted_reader_drop(c, reg.reader);
        for _ in 0..READERS {
            let mut ready = 0u64;
            assert_eq!(
                hirsel_core_conn_receive(c, gate.inbox, (&raw mut ready).cast(), 0, true)
                    .code_and_requested
                    & 0xff,
                0
            );
        }
        hirsel_core_inbox_drop(c, gate.inbox);

        let (started, deadline) = (Instant::now(), DURATION);
        let (mut publishes, mut next_tick) = (0u64, Duration::from_millis(1));
        while started.elapsed() < deadline {
            if started.elapsed() >= next_tick {
                publishes += 1;
                let _ = hirsel_core_posted_publish(
                    c,
                    reg.publisher,
                    make_shared_bytes(c, 65_536, publishes + 1),
                );
                crate::units_lang::pump(crate::units_lang::unit());
                next_tick += Duration::from_millis(1);
            } else {
                std::thread::sleep(Duration::from_micros(200));
            }
        }
        W2_STOP.store(true, Ordering::Release);
        hirsel_core_posted_publisher_drop(c, reg.publisher);
        let mut total = 0;
        for h in helpers {
            let mut ops = 0u64;
            assert_eq!(hirsel_core_join(c, h, (&raw mut ops).cast(), 0).status, 0);
            total += ops;
        }
        assert!(total > 0);
        crate::units_lang::pump(crate::units_lang::unit());
        assert_eq!((*c).available(), before, "W2 Posted leaked bytes");
        0
    }
}

unsafe extern "C" fn w2_owner_reader(c: *mut Context, out: *mut u8, input: *mut u8) -> u8 {
    // SAFETY: `input` holds `TwoClients { a: ask, b: gate }`.
    unsafe {
        let inp = input.cast::<TwoClients>().read();
        let reply = hirsel_core_conn_new(c, 1, 0, &cross_desc(8, &SHARED_OWNER), 8, 0);
        signal_ready(c, inp.b);
        let mut ops = 0u64;
        while !W2_STOP.load(Ordering::Acquire) {
            let mut back = hirsel_core_conn_client(reply.client);
            if hirsel_core_conn_send(c, inp.a, (&raw mut back).cast(), 0, true).outcome != 0 {
                hirsel_core_client_drop(c, back);
                break;
            }
            let mut node: *mut u8 = ptr::null_mut();
            if (hirsel_core_conn_receive(c, reply.inbox, (&raw mut node).cast(), 0, true)
                .code_and_requested
                & 0xff)
                != 0
            {
                break;
            }
            assert!(read_bytes_stamp(node) > 0);
            hirsel_core_shared_release(c, node);
            ops += 1;
        }
        hirsel_core_client_drop(c, inp.a);
        hirsel_core_client_drop(c, reply.client);
        hirsel_core_inbox_drop(c, reply.inbox);
        out.cast::<u64>().write(ops);
        0
    }
}

unsafe extern "C" fn w2_owner_unit(c: *mut Context, _out: *mut u8, _input: *mut u8) -> u8 {
    // SAFETY: root task acting as Baseline B Owner Unit.
    unsafe {
        let before = (*c).available();
        let ask = hirsel_core_conn_new(
            c,
            (READERS as u64).max(4) * 2,
            0,
            &cross_desc(8, &CLIENT_OWNER),
            8,
            0,
        );
        let gate = hirsel_core_conn_new(c, READERS as u64, 0, &cross_desc(8, &[]), 8, 0);
        let ent = entry(
            w2_owner_reader,
            cross_desc(16, &TWO_CLIENTS),
            cross_desc(8, &[]),
        );
        let mut helpers = Vec::with_capacity(READERS);
        for _ in 0..READERS {
            let mut inp = TwoClients {
                a: hirsel_core_conn_client(ask.client),
                b: hirsel_core_conn_client(gate.client),
            };
            helpers
                .push(hirsel_core_spawn_unit(c, 0, 1 << 20, (&raw mut inp).cast(), &ent, 0).task);
        }
        hirsel_core_client_drop(c, ask.client);
        hirsel_core_client_drop(c, gate.client);
        for _ in 0..READERS {
            let mut ready = 0u64;
            assert_eq!(
                hirsel_core_conn_receive(c, gate.inbox, (&raw mut ready).cast(), 0, true)
                    .code_and_requested
                    & 0xff,
                0
            );
        }
        hirsel_core_inbox_drop(c, gate.inbox);

        let mut cur = make_shared_bytes(c, 65_536, 1);
        let (started, deadline) = (Instant::now(), DURATION);
        let (mut publishes, mut next_tick, mut served) = (0u64, Duration::from_millis(1), 0u64);
        loop {
            let mut reply_ch: *mut ClientH = ptr::null_mut();
            if (hirsel_core_conn_receive(c, ask.inbox, (&raw mut reply_ch).cast(), 0, true)
                .code_and_requested
                & 0xff)
                != 0
            {
                break;
            }
            let elapsed = started.elapsed();
            if elapsed >= deadline && !W2_STOP.load(Ordering::Relaxed) {
                W2_STOP.store(true, Ordering::Release);
            } else if elapsed >= next_tick {
                publishes += 1;
                let fresh = make_shared_bytes(c, 65_536, publishes + 1);
                hirsel_core_shared_release(c, cur);
                cur = fresh;
                next_tick += Duration::from_millis(1);
            }
            let mut clone = hirsel_core_shared_share(cur);
            if hirsel_core_conn_send(c, reply_ch, (&raw mut clone).cast(), 0, true).outcome != 0 {
                hirsel_core_shared_release(c, clone);
            }
            hirsel_core_client_drop(c, reply_ch);
            served += 1;
            if served % 128 == 0 {
                crate::units_lang::pump(crate::units_lang::unit());
            }
        }
        hirsel_core_shared_release(c, cur);
        hirsel_core_inbox_drop(c, ask.inbox);
        let mut total = 0;
        for h in helpers {
            let mut ops = 0u64;
            assert_eq!(hirsel_core_join(c, h, (&raw mut ops).cast(), 0).status, 0);
            total += ops;
        }
        assert!(total > 0);
        crate::units_lang::pump(crate::units_lang::unit());
        assert_eq!((*c).available(), before, "W2 Baseline B leaked bytes");
        0
    }
}

pub(super) fn run_w2(mode: W2Mode) {
    W2_STOP.store(false, Ordering::SeqCst);
    W2_MODE.store(mode as usize, Ordering::SeqCst);
    let body = if mode == W2Mode::OwnerUnit {
        w2_owner_unit
    } else {
        w2_posted_writer
    };
    assert_eq!(
        crate::units::launch(1, READERS + 1, 0, 0, &|| run_root_fn(256 << 20, body)),
        0
    );
}
