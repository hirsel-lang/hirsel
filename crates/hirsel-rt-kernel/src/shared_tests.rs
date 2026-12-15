use super::*;
use crate::{
    causes, context,
    tasks::{
        self, Join, SchedulerProvider, hirsel_core_join,
        layout::{TaskLayout, ValueLayout},
        run_root,
    },
    unit::{cross::Cross, spawn::SpawnEntry},
    units::hooks::TEST_POOL_LOCK as POOL_LOCK,
    units_lang::{
        ClientH, hirsel_core_client_drop, hirsel_core_conn_new, hirsel_core_conn_receive,
        hirsel_core_conn_send, hirsel_core_inbox_drop, hirsel_core_spawn_unit,
    },
};
use hirsel_core_layout::{
    charge,
    cross::{CLIENT, SHARED},
};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

const PAYLOAD_BYTES: u64 = 256;
const NODE_CHARGE: u64 = charge::SHARED_NODE + PAYLOAD_BYTES;
const NESTED_CHARGE: u64 = charge::SHARED_NODE + 8;
const TIGHT_LIMIT: u64 = NODE_CHARGE + 128;
const CLOSED: u64 = 1;
const IDLE_MAGIC: u64 = 0xA11C_E001_CAFE_0002;

const CLIENT_OWNER: [[u64; 4]; 1] = [[0, CLIENT, 0, 0]];
const SHARED_OWNER: [[u64; 4]; 1] = [[0, SHARED, 0, 0]];
const CLIENT_PAIR: [[u64; 4]; 2] = [[0, CLIENT, 0, 0], [8, CLIENT, 0, 0]];
const CLIENT_TRIPLE: [[u64; 4]; 3] = [[0, CLIENT, 0, 0], [8, CLIENT, 0, 0], [16, CLIENT, 0, 0]];
const IDLE_HOME_INPUT_OWNERS: [[u64; 4]; 3] =
    [[0, SHARED, 0, 0], [8, CLIENT, 0, 0], [16, CLIENT, 0, 0]];

fn cross_plain(bytes: u64) -> Cross {
    Cross {
        bytes,
        owners: ptr::null(),
        count: 0,
        at: 0,
        len: bytes,
    }
}

fn cross_client() -> Cross {
    Cross {
        bytes: 8,
        owners: CLIENT_OWNER.as_ptr(),
        count: 1,
        at: 0,
        len: 8,
    }
}

fn cross_shared() -> Cross {
    Cross {
        bytes: 8,
        owners: SHARED_OWNER.as_ptr(),
        count: 1,
        at: 0,
        len: 8,
    }
}

fn cross_client_pair() -> Cross {
    Cross {
        bytes: 16,
        owners: CLIENT_PAIR.as_ptr(),
        count: 2,
        at: 0,
        len: 16,
    }
}

fn cross_client_triple() -> Cross {
    Cross {
        bytes: 24,
        owners: CLIENT_TRIPLE.as_ptr(),
        count: 3,
        at: 0,
        len: 24,
    }
}

fn cross_idle_home_input() -> Cross {
    Cross {
        bytes: 24,
        owners: IDLE_HOME_INPUT_OWNERS.as_ptr(),
        count: 3,
        at: 0,
        len: 24,
    }
}

fn value_layout(bytes: usize) -> ValueLayout {
    ValueLayout {
        bytes,
        align: 8,
        logical: bytes as u64,
        clean: None,
    }
}

fn run_root_fn(root_limit: u64, body: tasks::layout::Body) -> u8 {
    let mut ctx = context::new(root_limit);
    causes::task_start(&mut ctx).expect("start root causes");
    let mut arg = 0u64;
    let mut out = 0u64;
    // SAFETY: pinned stack context and arg/out slots live for the entire root run.
    unsafe {
        run_root(
            &raw mut ctx,
            body,
            (&raw mut arg).cast(),
            (&raw mut out).cast(),
            8,
            8,
            SchedulerProvider::default(),
        )
    }
}

#[repr(C)]
struct Clients {
    holders: *mut ClientH,
    park: *mut ClientH,
}

#[repr(C)]
struct IdleHomeInput {
    inner: *mut u8,
    to_reader: *mut ClientH,
    ready: *mut ClientH,
}

static NATIVE_IDLE_RECOVERED: AtomicBool = AtomicBool::new(false);

unsafe extern "C" fn native_idle_reader(c: *mut Context, out: *mut u8, input: *mut u8) -> u8 {
    // SAFETY: `input` carries observer's handshake client.
    unsafe {
        let to_obs = input.cast::<*mut ClientH>().read();
        let holders = hirsel_core_conn_new(c, 1, 64, &cross_shared(), 8, 0);
        let park = hirsel_core_conn_new(c, 1, 64, &cross_plain(8), 8, 0);
        assert!(!holders.inbox.is_null() && !park.inbox.is_null());
        let mut clients = Clients {
            holders: holders.client,
            park: park.client,
        };
        let sent = hirsel_core_conn_send(c, to_obs, (&raw mut clients).cast(), 0, true);
        assert_eq!((sent.status, sent.outcome), (0, 0));
        hirsel_core_client_drop(c, to_obs);

        let mut outer: *mut u8 = ptr::null_mut();
        let got = hirsel_core_conn_receive(c, holders.inbox, (&raw mut outer).cast(), 0, true);
        assert_eq!(got.code_and_requested, 0);
        let inner = outer.add(8).cast::<*mut u8>().read_unaligned();
        let val = inner.add(8).cast::<u64>().read_unaligned();
        hirsel_core_shared_release(c, outer);

        let mut word = 0u64;
        let parked = hirsel_core_conn_receive(c, park.inbox, (&raw mut word).cast(), 0, true);
        assert_eq!(parked.code_and_requested & 0xff, CLOSED);
        hirsel_core_inbox_drop(c, park.inbox);
        hirsel_core_inbox_drop(c, holders.inbox);
        out.cast::<u64>().write(val);
        0
    }
}

unsafe extern "C" fn native_idle_home(c: *mut Context, out: *mut u8, input: *mut u8) -> u8 {
    // SAFETY: `input` carries `IdleHomeInput`.
    unsafe {
        let args = input.cast::<IdleHomeInput>().read();
        let gate = hirsel_core_conn_new(c, 1, 64, &cross_plain(8), 8, 0);
        assert!(!gate.inbox.is_null());
        let mut gate_client = gate.client;
        let sent = hirsel_core_conn_send(c, args.ready, (&raw mut gate_client).cast(), 0, true);
        assert_eq!((sent.status, sent.outcome), (0, 0));
        hirsel_core_client_drop(c, args.ready);

        (*c).limit_enter(NESTED_CHARGE + 128).expect("home limit");
        let home_room = (*c).available();
        let mut inner_slot = args.inner;
        let outer = hirsel_core_shared_new(
            c,
            (&raw mut inner_slot).cast(),
            &cross_shared(),
            NESTED_CHARGE,
        );
        assert!(!outer.node.is_null());
        assert_eq!((*c).available(), home_room - NESTED_CHARGE);

        let mut for_reader = hirsel_core_shared_share(outer.node);
        let sent = hirsel_core_conn_send(c, args.to_reader, (&raw mut for_reader).cast(), 0, true);
        assert_eq!((sent.status, sent.outcome), (0, 0));
        hirsel_core_shared_release(c, outer.node);
        hirsel_core_client_drop(c, args.to_reader);

        let mut wake_word = 0u64;
        let woken = hirsel_core_conn_receive(c, gate.inbox, (&raw mut wake_word).cast(), 0, true);
        assert_eq!(woken.code_and_requested, 0);
        assert_eq!(wake_word, 1);
        NATIVE_IDLE_RECOVERED.store((*c).available() == home_room, Ordering::Release);
        assert_eq!((*c).available(), home_room);
        (*c).limit_exit();

        hirsel_core_inbox_drop(c, gate.inbox);
        out.cast::<u64>().write(1);
        0
    }
}

unsafe extern "C" fn native_idle_observer(c: *mut Context, out: *mut u8, _input: *mut u8) -> u8 {
    // SAFETY: live root task context on native pool.
    unsafe {
        let handshake = hirsel_core_conn_new(c, 1, 64, &cross_client_pair(), 16, 0);
        let home_ready = hirsel_core_conn_new(c, 1, 64, &cross_client(), 8, 0);
        let idle_probe = hirsel_core_conn_new(c, 1, 64, &cross_plain(8), 8, 0);
        assert!(
            !handshake.inbox.is_null()
                && !home_ready.inbox.is_null()
                && !idle_probe.inbox.is_null()
        );

        let mut reader_arg = handshake.client;
        let reader_entry = SpawnEntry {
            bridge: native_idle_reader,
            adapter: 0,
            layout: TaskLayout {
                input: value_layout(8),
                result: value_layout(8),
            },
            x: cross_client(),
            r: cross_plain(8),
        };
        let reader_task =
            hirsel_core_spawn_unit(c, 0, 8192, (&raw mut reader_arg).cast(), &reader_entry, 0);
        assert!(!reader_task.task.is_null());

        let mut clients = Clients {
            holders: ptr::null_mut(),
            park: ptr::null_mut(),
        };
        let got = hirsel_core_conn_receive(c, handshake.inbox, (&raw mut clients).cast(), 0, true);
        assert_eq!(got.code_and_requested, 0);

        let before_inner = (*c).available();
        let magic = IDLE_MAGIC;
        let inner =
            hirsel_core_shared_new(c, (&raw const magic).cast(), &cross_plain(8), NESTED_CHARGE);
        assert!(!inner.node.is_null());
        assert_eq!((*c).available(), before_inner - NESTED_CHARGE);

        let mut home_arg = IdleHomeInput {
            inner: hirsel_core_shared_share(inner.node),
            to_reader: clients.holders,
            ready: home_ready.client,
        };
        let home_entry = SpawnEntry {
            bridge: native_idle_home,
            adapter: 0,
            layout: TaskLayout {
                input: value_layout(24),
                result: value_layout(8),
            },
            x: cross_idle_home_input(),
            r: cross_plain(8),
        };
        let home_task =
            hirsel_core_spawn_unit(c, 0, 8192, (&raw mut home_arg).cast(), &home_entry, 0);
        assert!(!home_task.task.is_null());
        let target_room = (*c).available() + NESTED_CHARGE;
        hirsel_core_shared_release(c, inner.node);

        let mut home_gate_client: *mut ClientH = ptr::null_mut();
        let got_gate = hirsel_core_conn_receive(
            c,
            home_ready.inbox,
            (&raw mut home_gate_client).cast(),
            0,
            true,
        );
        assert_eq!(got_gate.code_and_requested, 0);

        while (*c).available() < target_room {
            let mut word = 0u64;
            let _ = hirsel_core_conn_receive(c, idle_probe.inbox, (&raw mut word).cast(), 0, false);
            crate::tasks::checkpoint();
        }
        assert_eq!((*c).available(), target_room);

        let mut go = 1u64;
        let wake = hirsel_core_conn_send(c, home_gate_client, (&raw mut go).cast(), 0, true);
        assert_eq!((wake.status, wake.outcome), (0, 0));
        hirsel_core_client_drop(c, home_gate_client);
        hirsel_core_client_drop(c, clients.park);

        let mut home_out = 0u64;
        let j_home: Join = hirsel_core_join(c, home_task.task, (&raw mut home_out).cast(), 0);
        assert_eq!((j_home.kind, j_home.status, home_out), (0, 0, 1));
        let mut reader_out = 0u64;
        let j_reader: Join = hirsel_core_join(c, reader_task.task, (&raw mut reader_out).cast(), 0);
        assert_eq!(
            (j_reader.kind, j_reader.status, reader_out),
            (0, 0, IDLE_MAGIC)
        );

        hirsel_core_client_drop(c, idle_probe.client);
        hirsel_core_inbox_drop(c, idle_probe.inbox);
        hirsel_core_inbox_drop(c, home_ready.inbox);
        hirsel_core_inbox_drop(c, handshake.inbox);
        out.cast::<u64>().write(0);
        0
    }
}

#[test]
fn native_remote_last_drop_wakes_idle_home_without_other_arrivals() {
    let _guard = POOL_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    NATIVE_IDLE_RECOVERED.store(false, Ordering::Release);
    let status = crate::units::launch(1, 3, 0, 0, &|| run_root_fn(1 << 20, native_idle_observer));
    assert_eq!(status, 0);
    assert!(NATIVE_IDLE_RECOVERED.load(Ordering::Acquire));
}

const REMOTE_ROUNDS: u64 = 1024;

unsafe extern "C" fn native_busy_reader(c: *mut Context, out: *mut u8, input: *mut u8) -> u8 {
    // SAFETY: `input` carries home's handshake client.
    unsafe {
        let to_home = input.cast::<*mut ClientH>().read();
        let holders = hirsel_core_conn_new(c, 1, 64, &cross_shared(), 8, 0);
        let park = hirsel_core_conn_new(c, 1, 64, &cross_plain(8), 8, 0);
        assert!(!holders.inbox.is_null() && !park.inbox.is_null());
        let mut clients = Clients {
            holders: holders.client,
            park: park.client,
        };
        let sent = hirsel_core_conn_send(c, to_home, (&raw mut clients).cast(), 0, true);
        assert_eq!((sent.status, sent.outcome), (0, 0));

        let mut first_word = 0;
        for round in 0..REMOTE_ROUNDS {
            let mut holder: *mut u8 = ptr::null_mut();
            let got = hirsel_core_conn_receive(c, holders.inbox, (&raw mut holder).cast(), 0, true);
            assert_eq!(got.code_and_requested, 0);
            let middle = holder.add(8).cast::<*mut u8>().read_unaligned();
            let inner = middle.add(8).cast::<*mut u8>().read_unaligned();
            first_word = inner.add(8).cast::<u64>().read_unaligned();
            assert_eq!(first_word, 0xCAFE_BABE + round);
            hirsel_core_shared_release(c, holder);
        }
        hirsel_core_client_drop(c, to_home);

        let mut word = 0u64;
        let parked = hirsel_core_conn_receive(c, park.inbox, (&raw mut word).cast(), 0, true);
        assert_eq!(parked.code_and_requested & 0xff, CLOSED);
        hirsel_core_inbox_drop(c, park.inbox);
        hirsel_core_inbox_drop(c, holders.inbox);
        out.cast::<u64>().write(first_word);
        0
    }
}

unsafe extern "C" fn native_busy_home(c: *mut Context, out: *mut u8, _input: *mut u8) -> u8 {
    // SAFETY: live root task context on native pool.
    unsafe {
        let handshake = hirsel_core_conn_new(c, 1, 64, &cross_client_pair(), 16, 0);
        let idle = hirsel_core_conn_new(c, 1, 64, &cross_plain(8), 8, 0);
        assert!(!handshake.inbox.is_null() && !idle.inbox.is_null());

        let mut arg = handshake.client;
        let entry = SpawnEntry {
            bridge: native_busy_reader,
            adapter: 0,
            layout: TaskLayout {
                input: value_layout(8),
                result: value_layout(8),
            },
            x: cross_client(),
            r: cross_plain(8),
        };
        let spawned = hirsel_core_spawn_unit(c, 0, 8192, (&raw mut arg).cast(), &entry, 0);
        assert!(!spawned.task.is_null());

        let mut clients = Clients {
            holders: ptr::null_mut(),
            park: ptr::null_mut(),
        };
        let got = hirsel_core_conn_receive(c, handshake.inbox, (&raw mut clients).cast(), 0, true);
        assert_eq!(got.code_and_requested, 0);

        (*c).limit_enter(TIGHT_LIMIT).expect("tight limit");
        let room = (*c).available();
        let mut payload = [0u64; (PAYLOAD_BYTES / 8) as usize];
        for round in 0..REMOTE_ROUNDS {
            payload[0] = 0xCAFE_BABE + round;
            let inner = hirsel_core_shared_new(
                c,
                payload.as_ptr().cast(),
                &cross_plain(PAYLOAD_BYTES),
                NODE_CHARGE,
            );
            assert!(!inner.node.is_null());
            assert_eq!((*c).available(), room - NODE_CHARGE);

            let mut holder = hirsel_core_shared_share(inner.node);
            hirsel_core_shared_release(c, inner.node);
            assert_eq!((*c).available(), room - NODE_CHARGE);
            for depth in 0..2 {
                let before = GLOBAL_LOOKUPS.with(Cell::get);
                let outer = hirsel_core_shared_new(
                    c,
                    (&raw const holder).cast(),
                    &cross_shared(),
                    NESTED_CHARGE,
                );
                assert!(!outer.node.is_null());
                if depth == 1 {
                    assert_eq!(GLOBAL_LOOKUPS.with(Cell::get), before);
                }
                holder = outer.node;
            }
            assert_eq!((*c).available(), room - NODE_CHARGE - 2 * NESTED_CHARGE);

            // Move the sole holder so even an immediate read must refund remotely.
            let sent = hirsel_core_conn_send(c, clients.holders, (&raw mut holder).cast(), 0, true);
            assert_eq!((sent.status, sent.outcome), (0, 0));
            while (*c).available() < room {
                let mut word = 0u64;
                let _ = hirsel_core_conn_receive(c, idle.inbox, (&raw mut word).cast(), 0, false);
                crate::tasks::checkpoint();
            }
            assert_eq!((*c).available(), room);
        }

        loop {
            let mut none = Clients {
                holders: ptr::null_mut(),
                park: ptr::null_mut(),
            };
            let ack =
                hirsel_core_conn_receive(c, handshake.inbox, (&raw mut none).cast(), 0, false);
            if ack.code_and_requested & 0xff == CLOSED {
                break;
            }
            crate::tasks::checkpoint();
        }

        // Recovered room must fund a fresh Shared allocation under the tight limit.
        payload[0] = 0x1234_5678;
        let second = hirsel_core_shared_new(
            c,
            payload.as_ptr().cast(),
            &cross_plain(PAYLOAD_BYTES),
            NODE_CHARGE,
        );
        assert!(
            !second.node.is_null(),
            "tight limit must admit a second Shared after refund recovery"
        );
        hirsel_core_shared_release(c, second.node);
        assert_eq!((*c).available(), room);
        (*c).limit_exit();

        hirsel_core_client_drop(c, clients.park);
        hirsel_core_client_drop(c, clients.holders);
        let mut read = 0u64;
        let j: Join = hirsel_core_join(c, spawned.task, (&raw mut read).cast(), 0);
        assert_eq!(
            (j.kind, j.status, read),
            (0, 0, 0xCAFE_BABE + REMOTE_ROUNDS - 1)
        );
        hirsel_core_client_drop(c, idle.client);
        hirsel_core_inbox_drop(c, idle.inbox);
        hirsel_core_inbox_drop(c, handshake.inbox);
        out.cast::<u64>().write(0);
        0
    }
}

#[test]
fn native_busy_home_recovers_remote_last_drop_without_reader_resuming() {
    let _guard = POOL_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let status = crate::units::launch(1, 2, 0, 0, &|| run_root_fn(1 << 20, native_busy_home));
    assert_eq!(status, 0);
}

#[repr(C)]
struct SuccessorClients {
    holders: *mut ClientH,
    release_gate: *mut ClientH,
    park: *mut ClientH,
}

static NATIVE_WAIT_HELPER_EXIT: AtomicBool = AtomicBool::new(true);
static NATIVE_SUCCESSOR_ROUNDS: AtomicU64 = AtomicU64::new(0);

unsafe extern "C" fn native_successor_reader(c: *mut Context, out: *mut u8, input: *mut u8) -> u8 {
    // SAFETY: `input` carries owner's handshake client.
    unsafe {
        let to_owner = input.cast::<*mut ClientH>().read();
        let holders = hirsel_core_conn_new(c, 1, 64, &cross_shared(), 8, 0);
        let release_gate = hirsel_core_conn_new(c, 1, 64, &cross_plain(8), 8, 0);
        let park = hirsel_core_conn_new(c, 1, 64, &cross_plain(8), 8, 0);
        assert!(!holders.inbox.is_null() && !release_gate.inbox.is_null() && !park.inbox.is_null());
        let mut clients = SuccessorClients {
            holders: holders.client,
            release_gate: release_gate.client,
            park: park.client,
        };
        let sent = hirsel_core_conn_send(c, to_owner, (&raw mut clients).cast(), 0, true);
        assert_eq!((sent.status, sent.outcome), (0, 0));
        hirsel_core_client_drop(c, to_owner);

        let mut holder: *mut u8 = ptr::null_mut();
        let got = hirsel_core_conn_receive(c, holders.inbox, (&raw mut holder).cast(), 0, true);
        assert_eq!(got.code_and_requested, 0);
        let first_word = holder.add(8).cast::<u64>().read_unaligned();

        if NATIVE_WAIT_HELPER_EXIT.load(Ordering::Acquire) {
            let mut go = 0u64;
            let gate =
                hirsel_core_conn_receive(c, release_gate.inbox, (&raw mut go).cast(), 0, true);
            assert_eq!(gate.code_and_requested, 0);
            assert_eq!(go, 1);
        }

        hirsel_core_shared_release(c, holder);

        let mut word = 0u64;
        let parked = hirsel_core_conn_receive(c, park.inbox, (&raw mut word).cast(), 0, true);
        assert_eq!(parked.code_and_requested & 0xff, CLOSED);
        hirsel_core_inbox_drop(c, park.inbox);
        hirsel_core_inbox_drop(c, release_gate.inbox);
        hirsel_core_inbox_drop(c, holders.inbox);
        out.cast::<u64>().write(first_word);
        0
    }
}

unsafe extern "C" fn native_helper_home(c: *mut Context, out: *mut u8, input: *mut u8) -> u8 {
    // SAFETY: `input` carries reader's holders client.
    unsafe {
        let to_reader = input.cast::<*mut ClientH>().read();
        let mut payload = [0u64; (PAYLOAD_BYTES / 8) as usize];
        payload[0] = 0xBEEF_4242;
        let node = hirsel_core_shared_new(
            c,
            payload.as_ptr().cast(),
            &cross_plain(PAYLOAD_BYTES),
            NODE_CHARGE,
        );
        assert!(!node.node.is_null());
        let mut for_reader = hirsel_core_shared_share(node.node);
        let sent = hirsel_core_conn_send(c, to_reader, (&raw mut for_reader).cast(), 0, true);
        assert_eq!((sent.status, sent.outcome), (0, 0));
        hirsel_core_shared_release(c, node.node);
        hirsel_core_client_drop(c, to_reader);
        out.cast::<u64>().write(1);
        0
    }
}

unsafe extern "C" fn native_successor_owner(c: *mut Context, out: *mut u8, _input: *mut u8) -> u8 {
    // SAFETY: live root task context on native pool.
    unsafe {
        let handshake = hirsel_core_conn_new(c, 1, 64, &cross_client_triple(), 24, 0);
        let idle = hirsel_core_conn_new(c, 1, 64, &cross_plain(8), 8, 0);
        assert!(!handshake.inbox.is_null() && !idle.inbox.is_null());

        let mut reader_arg = handshake.client;
        let reader_entry = SpawnEntry {
            bridge: native_successor_reader,
            adapter: 0,
            layout: TaskLayout {
                input: value_layout(8),
                result: value_layout(8),
            },
            x: cross_client(),
            r: cross_plain(8),
        };
        let reader_task =
            hirsel_core_spawn_unit(c, 0, 8192, (&raw mut reader_arg).cast(), &reader_entry, 0);
        assert!(!reader_task.task.is_null());

        let mut clients = SuccessorClients {
            holders: ptr::null_mut(),
            release_gate: ptr::null_mut(),
            park: ptr::null_mut(),
        };
        let got = hirsel_core_conn_receive(c, handshake.inbox, (&raw mut clients).cast(), 0, true);
        assert_eq!(got.code_and_requested, 0);

        let owner_room = (*c).available();
        let mut helper_arg = clients.holders;
        let helper_entry = SpawnEntry {
            bridge: native_helper_home,
            adapter: 0,
            layout: TaskLayout {
                input: value_layout(8),
                result: value_layout(8),
            },
            x: cross_client(),
            r: cross_plain(8),
        };
        let helper_task =
            hirsel_core_spawn_unit(c, 0, 8192, (&raw mut helper_arg).cast(), &helper_entry, 0);
        assert!(!helper_task.task.is_null());

        let mut helper_out = 0u64;
        let j_helper: Join = hirsel_core_join(c, helper_task.task, (&raw mut helper_out).cast(), 0);
        assert_eq!((j_helper.kind, j_helper.status, helper_out), (0, 0, 1));

        if NATIVE_WAIT_HELPER_EXIT.load(Ordering::Acquire) {
            assert_eq!(
                (*c).available(),
                owner_room - NODE_CHARGE,
                "owner must retain surviving Shared charge until remote last drop"
            );
            let mut go = 1u64;
            let sent =
                hirsel_core_conn_send(c, clients.release_gate, (&raw mut go).cast(), 0, true);
            assert_eq!((sent.status, sent.outcome), (0, 0));
        }

        while (*c).available() < owner_room {
            let mut word = 0u64;
            let _ = hirsel_core_conn_receive(c, idle.inbox, (&raw mut word).cast(), 0, false);
            crate::tasks::checkpoint();
        }
        assert_eq!((*c).available(), owner_room);
        NATIVE_SUCCESSOR_ROUNDS.fetch_add(1, Ordering::Relaxed);

        hirsel_core_client_drop(c, clients.release_gate);
        hirsel_core_client_drop(c, clients.park);
        let mut reader_out = 0u64;
        let j_reader: Join = hirsel_core_join(c, reader_task.task, (&raw mut reader_out).cast(), 0);
        assert_eq!(
            (j_reader.kind, j_reader.status, reader_out),
            (0, 0, 0xBEEF_4242)
        );

        hirsel_core_client_drop(c, idle.client);
        hirsel_core_inbox_drop(c, idle.inbox);
        hirsel_core_inbox_drop(c, handshake.inbox);
        out.cast::<u64>().write(0);
        0
    }
}

#[test]
fn native_helper_home_exit_hands_surviving_shared_charge_to_owner() {
    let _guard = POOL_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    NATIVE_SUCCESSOR_ROUNDS.store(0, Ordering::Relaxed);

    NATIVE_WAIT_HELPER_EXIT.store(true, Ordering::Release);
    let status = crate::units::launch(1, 3, 0, 0, &|| run_root_fn(1 << 20, native_successor_owner));
    assert_eq!(status, 0);

    NATIVE_WAIT_HELPER_EXIT.store(false, Ordering::Release);
    for _ in 0..12 {
        let status =
            crate::units::launch(1, 3, 0, 0, &|| run_root_fn(1 << 20, native_successor_owner));
        assert_eq!(status, 0);
    }
    assert_eq!(NATIVE_SUCCESSOR_ROUNDS.load(Ordering::Relaxed), 13);
}
