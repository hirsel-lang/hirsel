use super::tests::{run_root_fn, value_layout};
use super::*;
use crate::{
    block::Block,
    shared::{hirsel_core_shared_new, hirsel_core_shared_release},
    tasks::{self, hirsel_core_join, layout::TaskLayout},
    unit::{cross::Cross, spawn::SpawnEntry},
    units_lang::{
        ClientH, hirsel_core_client_drop, hirsel_core_conn_client, hirsel_core_conn_new,
        hirsel_core_conn_receive, hirsel_core_conn_send, hirsel_core_inbox_drop,
        hirsel_core_spawn_unit,
    },
};
use hirsel_core_layout::{
    charge,
    cross::{CLIENT, POSTED_READER, SEQ, SHARED},
};
use std::{
    ptr,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

#[path = "posted_bench_w1_w2.rs"]
mod w1_w2;

const SHARED_BYTES_NODE_CHARGE: u64 = charge::SHARED_NODE + 24;
const WORD64_CHARGE: u64 = charge::SHARED_NODE + 64;
const BYTES_OWNERS: [[u64; 4]; 1] = [[0, SEQ, 1, 1]];
const SHARED_OWNER: [[u64; 4]; 1] = [[0, SHARED, 0, 0]];
const CLIENT_OWNER: [[u64; 4]; 1] = [[0, CLIENT, 0, 0]];
const READER_OWNER: [[u64; 4]; 1] = [[0, POSTED_READER, 0, 0]];
const TWO_CLIENTS: [[u64; 4]; 2] = [[0, CLIENT, 0, 0], [8, CLIENT, 0, 0]];
const READER_AND_CLIENT: [[u64; 4]; 2] = [[0, POSTED_READER, 0, 0], [8, CLIENT, 0, 0]];

#[repr(C)]
struct BytesCarrier {
    ptr: u64,
    len: u64,
    cap: u64,
}
#[repr(C)]
struct Word64 {
    v: u64,
    _pad: [u64; 7],
}
#[repr(C)]
struct TwoClients {
    a: *mut ClientH,
    b: *mut ClientH,
}
#[repr(C)]
struct ReaderGate {
    reader: *mut PostedRoot,
    gate: *mut ClientH,
}

fn cross_desc(bytes: u64, owners: &'static [[u64; 4]]) -> Cross {
    Cross {
        bytes,
        owners: if owners.is_empty() {
            ptr::null()
        } else {
            owners.as_ptr()
        },
        count: owners.len() as u64,
        at: 0,
        len: bytes,
    }
}

fn entry(bridge: tasks::layout::Body, x: Cross, r: Cross) -> SpawnEntry {
    SpawnEntry {
        bridge,
        adapter: 0,
        layout: TaskLayout {
            input: value_layout(x.bytes as usize),
            result: value_layout(r.bytes as usize),
        },
        x,
        r,
    }
}

fn shared_bytes_charge(len: usize) -> u64 {
    SHARED_BYTES_NODE_CHARGE + (len as u64).div_ceil(8) * 8
}

unsafe fn make_shared_bytes(c: *mut Context, len: usize, stamp: u64) -> *mut u8 {
    // SAFETY: `c` is a live task context; allocated buffer transfers into `Shared[Bytes]`.
    unsafe {
        let buf_charge = (len as u64).div_ceil(8) * 8;
        let buf = Block::new(&*c, Some(buf_charge), len, 8)
            .expect("alloc bytes")
            .into_raw()
            .as_ptr();
        if len >= 8 {
            buf.cast::<u64>().write_unaligned(stamp);
            if len >= 16 {
                buf.add(len - 8).cast::<u64>().write_unaligned(stamp);
            }
        }
        let carrier = BytesCarrier {
            ptr: buf as u64,
            len: len as u64,
            cap: len as u64,
        };
        let desc = cross_desc(24, &BYTES_OWNERS);
        let made = hirsel_core_shared_new(
            c,
            (&raw const carrier).cast(),
            &desc,
            SHARED_BYTES_NODE_CHARGE,
        );
        assert!(!made.node.is_null(), "shared_new(Bytes) refused");
        made.node
    }
}

unsafe fn read_bytes_stamp(node: *mut u8) -> u64 {
    // SAFETY: `node` is a live `Shared[Bytes]` holder.
    unsafe { (node.add(8).cast::<u64>().read_unaligned() as *const u64).read_unaligned() }
}

unsafe fn make_shared_word64(c: *mut Context, val: u64) -> *mut u8 {
    let w = Word64 {
        v: val,
        _pad: [0; 7],
    };
    let desc = cross_desc(64, &[]);
    // SAFETY: `c` is a live task context; `w` is initialized for 64 bytes.
    let made = unsafe { hirsel_core_shared_new(c, (&raw const w).cast(), &desc, WORD64_CHARGE) };
    assert!(!made.node.is_null(), "shared_new(Word64) refused");
    made.node
}

unsafe fn read_word64(node: *mut u8) -> u64 {
    // SAFETY: `node` is a live `Shared[Word64]` holder.
    unsafe { node.add(8).cast::<u64>().read_unaligned() }
}

unsafe fn signal_ready(c: *mut Context, gate: *mut ClientH) {
    // SAFETY: live gate client.
    unsafe {
        let mut ready = 1u64;
        let s = hirsel_core_conn_send(c, gate, (&raw mut ready).cast(), 0, true);
        assert_eq!((s.status, s.outcome), (0, 0));
        hirsel_core_client_drop(c, gate);
    }
}

static W3_STOP: AtomicBool = AtomicBool::new(false);
unsafe extern "C" fn w3_reader(c: *mut Context, out: *mut u8, input: *mut u8) -> u8 {
    // SAFETY: `input` holds `ReaderGate`.
    unsafe {
        let inp = input.cast::<ReaderGate>().read();
        signal_ready(c, inp.gate);
        let (mut last_ver, mut ops) = (0u64, 0u64);
        while !W3_STOP.load(Ordering::Acquire) {
            let snap = hirsel_core_posted_read(inp.reader);
            assert!(snap.version >= last_ver);
            assert_eq!(read_word64(snap.node), snap.version);
            last_ver = snap.version;
            hirsel_core_shared_release(c, snap.node);
            ops += 1;
            if ops % 2048 == 0 {
                crate::tasks::checkpoint();
            }
        }
        hirsel_core_posted_reader_drop(c, inp.reader);
        out.cast::<u64>().write(ops);
        0
    }
}

unsafe extern "C" fn w3_writer(c: *mut Context, _out: *mut u8, _input: *mut u8) -> u8 {
    // SAFETY: root task on 8-worker pool (1W x 7R).
    unsafe {
        let before = (*c).available();
        let reg = hirsel_core_posted_new(c, make_shared_word64(c, 1));
        let gate = hirsel_core_conn_new(c, 7, 0, &cross_desc(8, &[]), 8, 0);
        let ent = entry(
            w3_reader,
            cross_desc(16, &READER_AND_CLIENT),
            cross_desc(8, &[]),
        );
        let mut helpers = Vec::with_capacity(7);
        for _ in 0..7 {
            let mut inp = ReaderGate {
                reader: hirsel_core_posted_reader(reg.reader),
                gate: hirsel_core_conn_client(gate.client),
            };
            helpers
                .push(hirsel_core_spawn_unit(c, 0, 1 << 20, (&raw mut inp).cast(), &ent, 0).task);
        }
        hirsel_core_client_drop(c, gate.client);
        hirsel_core_posted_reader_drop(c, reg.reader);
        for _ in 0..7 {
            let mut ready = 0u64;
            assert_eq!(
                hirsel_core_conn_receive(c, gate.inbox, (&raw mut ready).cast(), 0, true)
                    .code_and_requested
                    & 0xff,
                0
            );
        }
        hirsel_core_inbox_drop(c, gate.inbox);

        let (started, deadline) = (Instant::now(), Duration::from_millis(15));
        let mut publishes = 0u64;
        while started.elapsed() < deadline {
            let node = make_shared_word64(c, publishes + 2);
            let ver = hirsel_core_posted_publish(c, reg.publisher, node);
            publishes += 1;
            assert_eq!(ver, publishes + 1);
            if publishes % 64 == 0 {
                crate::units_lang::pump(crate::units_lang::unit());
            }
        }
        assert!(publishes > 0);
        W3_STOP.store(true, Ordering::Release);
        hirsel_core_posted_publisher_drop(c, reg.publisher);

        for h in helpers {
            let mut ops = 0u64;
            assert_eq!(hirsel_core_join(c, h, (&raw mut ops).cast(), 0).status, 0);
            assert!(ops > 0, "W3 reader starvation");
        }
        crate::units_lang::pump(crate::units_lang::unit());
        assert_eq!((*c).available(), before, "W3 leaked bytes");
        0
    }
}

fn run_w3() {
    W3_STOP.store(false, Ordering::SeqCst);
    assert_eq!(
        crate::units::launch(1, 8, 0, 0, &|| run_root_fn(256 << 20, w3_writer)),
        0
    );
}

const W4_VERSIONS: u64 = 32;
static W4_R1_HOLDING: AtomicBool = AtomicBool::new(false);
static W4_WRITER_EXITED: AtomicBool = AtomicBool::new(false);
static W4_R1_RELEASE: AtomicBool = AtomicBool::new(false);
static W4_R1_DROPPED_V1: AtomicBool = AtomicBool::new(false);
static W4_R2_STOP: AtomicBool = AtomicBool::new(false);

unsafe extern "C" fn w4_r1(c: *mut Context, out: *mut u8, input: *mut u8) -> u8 {
    // SAFETY: `input` is `Reader[Bytes]`.
    unsafe {
        let reader = input.cast::<*mut PostedRoot>().read();
        let snap1 = hirsel_core_posted_read(reader);
        assert_eq!((snap1.version, read_bytes_stamp(snap1.node)), (1, 1));
        W4_R1_HOLDING.store(true, Ordering::Release);
        let stall = Duration::from_millis(5);
        let started = Instant::now();
        while started.elapsed() < stall || !W4_R1_RELEASE.load(Ordering::Acquire) {
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(W4_WRITER_EXITED.load(Ordering::Acquire));
        assert_eq!(read_bytes_stamp(snap1.node), 1);
        hirsel_core_shared_release(c, snap1.node);
        W4_R1_DROPPED_V1.store(true, Ordering::Release);
        while !W4_R2_STOP.load(Ordering::Acquire) {
            std::thread::sleep(Duration::from_millis(1));
        }
        let fin = hirsel_core_posted_read(reader);
        let target = W4_VERSIONS;
        assert_eq!((fin.version, read_bytes_stamp(fin.node)), (target, target));
        hirsel_core_shared_release(c, fin.node);
        hirsel_core_posted_reader_drop(c, reader);
        out.cast::<u64>().write(1);
        0
    }
}

unsafe extern "C" fn w4_r2(c: *mut Context, out: *mut u8, input: *mut u8) -> u8 {
    // SAFETY: `input` is `Reader[Bytes]`.
    unsafe {
        let reader = input.cast::<*mut PostedRoot>().read();
        let (mut last_ver, mut reads) = (0u64, 0u64);
        while !W4_R2_STOP.load(Ordering::Acquire) {
            let snap = hirsel_core_posted_read(reader);
            assert!(snap.version >= last_ver && read_bytes_stamp(snap.node) == snap.version);
            last_ver = snap.version;
            hirsel_core_shared_release(c, snap.node);
            reads += 1;
            if reads % 512 == 0 {
                crate::tasks::checkpoint();
            }
        }
        assert_eq!(last_ver, W4_VERSIONS);
        hirsel_core_posted_reader_drop(c, reader);
        out.cast::<u64>().write(reads);
        0
    }
}

unsafe extern "C" fn w4_writer(c: *mut Context, _out: *mut u8, input: *mut u8) -> u8 {
    // SAFETY: `input` is setup `*mut ClientH`.
    unsafe {
        let setup = input.cast::<*mut ClientH>().read();
        let reg = hirsel_core_posted_new(c, make_shared_bytes(c, 65_536, 1));
        let (mut r1, mut r2) = (hirsel_core_posted_reader(reg.reader), reg.reader);
        assert_eq!(
            hirsel_core_conn_send(c, setup, (&raw mut r1).cast(), 0, true).outcome,
            0
        );
        assert_eq!(
            hirsel_core_conn_send(c, setup, (&raw mut r2).cast(), 0, true).outcome,
            0
        );
        hirsel_core_client_drop(c, setup);
        while !W4_R1_HOLDING.load(Ordering::Acquire) {
            crate::tasks::checkpoint();
            std::thread::yield_now();
        }
        for v in 2..=W4_VERSIONS {
            let got = hirsel_core_posted_publish(c, reg.publisher, make_shared_bytes(c, 65_536, v));
            assert_eq!(got, v);
            crate::units_lang::pump(crate::units_lang::unit());
        }
        hirsel_core_posted_publisher_drop(c, reg.publisher);
        0
    }
}

unsafe extern "C" fn w4_owner(c: *mut Context, _out: *mut u8, _input: *mut u8) -> u8 {
    // SAFETY: root task on 4-worker pool.
    unsafe {
        let before = (*c).available();
        let rdr_desc = cross_desc(8, &READER_OWNER);
        let setup = hirsel_core_conn_new(c, 2, 0, &rdr_desc, 8, 0);
        let w_ent = entry(w4_writer, cross_desc(8, &CLIENT_OWNER), cross_desc(0, &[]));
        let mut init = setup.client;
        let w_lim = shared_bytes_charge(65_536) * 4 + charge::POSTED_ROOT + 4096;
        let writer = hirsel_core_spawn_unit(c, 0, w_lim, (&raw mut init).cast(), &w_ent, 0);

        let (mut r1_h, mut r2_h): (*mut PostedRoot, *mut PostedRoot) =
            (ptr::null_mut(), ptr::null_mut());
        assert_eq!(
            hirsel_core_conn_receive(c, setup.inbox, (&raw mut r1_h).cast(), 0, true)
                .code_and_requested
                & 0xff,
            0
        );
        assert_eq!(
            hirsel_core_conn_receive(c, setup.inbox, (&raw mut r2_h).cast(), 0, true)
                .code_and_requested
                & 0xff,
            0
        );
        hirsel_core_inbox_drop(c, setup.inbox);

        let r1 = hirsel_core_spawn_unit(
            c,
            0,
            1 << 20,
            (&raw mut r1_h).cast(),
            &entry(w4_r1, rdr_desc, cross_desc(8, &[])),
            0,
        );
        let r2 = hirsel_core_spawn_unit(
            c,
            0,
            1 << 20,
            (&raw mut r2_h).cast(),
            &entry(w4_r2, rdr_desc, cross_desc(8, &[])),
            0,
        );

        let mut w_out = 0u64;
        assert_eq!(
            hirsel_core_join(c, writer.task, (&raw mut w_out).cast(), 0).status,
            0
        );
        W4_WRITER_EXITED.store(true, Ordering::Release);

        let one = shared_bytes_charge(65_536);
        let (exp2, exp1) = (one * 2 + charge::POSTED_ROOT, one + charge::POSTED_ROOT);
        let h_charge = (256 + 8 + 32 + (1 << 20)) * 2;
        let wait_retained = |target: u64| {
            let t0 = Instant::now();
            loop {
                // SAFETY: running on root task context in its own unit.
                let cur = unsafe {
                    crate::units_lang::pump(crate::units_lang::unit());
                    before.saturating_sub((*c).available() + h_charge)
                };
                if cur == target || t0.elapsed() > Duration::from_millis(100) {
                    return cur;
                }
                std::thread::sleep(Duration::from_millis(1));
            }
        };
        let after_exit = wait_retained(exp2);
        assert_eq!(after_exit, exp2);

        W4_R1_RELEASE.store(true, Ordering::Release);
        while !W4_R1_DROPPED_V1.load(Ordering::Acquire) {
            std::thread::sleep(Duration::from_millis(1));
        }
        let after_r1_drop = wait_retained(exp1);
        assert_eq!(after_r1_drop, exp1);

        W4_R2_STOP.store(true, Ordering::Release);
        let (mut r1_out, mut r2_out) = (0u64, 0u64);
        assert_eq!(
            hirsel_core_join(c, r1.task, (&raw mut r1_out).cast(), 0).status,
            0
        );
        assert_eq!(
            hirsel_core_join(c, r2.task, (&raw mut r2_out).cast(), 0).status,
            0
        );
        crate::units_lang::pump(crate::units_lang::unit());
        let final_leak = before.saturating_sub((*c).available());
        assert_eq!(final_leak, 0, "W4 leaked {final_leak} bytes");

        let before_u = (*c).available();
        let ch = hirsel_core_conn_new(c, 2, 0, &rdr_desc, 8, 0);
        let reg = hirsel_core_posted_new(c, make_shared_bytes(c, 65_536, 42));
        hirsel_core_posted_publisher_drop(c, reg.publisher);
        let mut r_item = reg.reader;
        assert_eq!(
            hirsel_core_conn_send(c, ch.client, (&raw mut r_item).cast(), 0, false).outcome,
            0
        );
        hirsel_core_client_drop(c, ch.client);
        hirsel_core_inbox_drop(c, ch.inbox);
        crate::units_lang::pump(crate::units_lang::unit());
        let undeliv_leak = before_u.saturating_sub((*c).available());
        assert_eq!(undeliv_leak, 0, "W4 undelivered drop leaked {undeliv_leak}");
        0
    }
}

fn run_w4() {
    W4_R1_HOLDING.store(false, Ordering::SeqCst);
    W4_WRITER_EXITED.store(false, Ordering::SeqCst);
    W4_R1_RELEASE.store(false, Ordering::SeqCst);
    W4_R1_DROPPED_V1.store(false, Ordering::SeqCst);
    W4_R2_STOP.store(false, Ordering::SeqCst);
    assert_eq!(
        crate::units::launch(1, 4, 0, 0, &|| run_root_fn(32 << 20, w4_owner)),
        0
    );
}

#[test]
fn posted_bench_smoke_all_contenders() {
    let _guard = super::tests::POOL_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    w1_w2::run_w1(false);
    w1_w2::run_w1(true);
    w1_w2::run_w2(w1_w2::W2Mode::PostedIfNewer);
    w1_w2::run_w2(w1_w2::W2Mode::PostedRead);
    w1_w2::run_w2(w1_w2::W2Mode::OwnerUnit);
    run_w3();
    run_w4();
}
