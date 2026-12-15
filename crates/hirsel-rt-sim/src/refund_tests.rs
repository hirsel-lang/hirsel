use crate::{
    SimCoordinator, SimProfile, SimRunOutcome, SkewMode, launch_sim_with,
    sim_tests::{
        CROSS_CLIENT, SIM_POOL_LOCK, cross_client, cross_plain, run_root_fn, value_layout,
    },
};
use hirsel_rt_kernel::{
    Context,
    shared::{hirsel_core_shared_new, hirsel_core_shared_release, hirsel_core_shared_share},
    tasks::{Join, hirsel_core_join, layout::TaskLayout},
    unit::{cross::Cross, spawn::SpawnEntry},
    units_lang::{
        ClientH, hirsel_core_client_drop, hirsel_core_conn_new, hirsel_core_conn_receive,
        hirsel_core_conn_send, hirsel_core_inbox_drop, hirsel_core_spawn_unit,
    },
};
use std::{
    ptr,
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
};

const PAYLOAD_BYTES: u64 = 256;
// CONC-15: a node admits its payload's size + 40, rounded up to 8.
const NODE_CHARGE: u64 = PAYLOAD_BYTES + 40;
const TIGHT_LIMIT: u64 = NODE_CHARGE + 128;
const PROBE_ROUNDS: u64 = 100_000;
const CLOSED: u64 = 1;
const CROSS_SHARED: u64 = 3;
const SHARED_OWNER: [[u64; 4]; 1] = [[0, CROSS_SHARED, 0, 0]];
const CLIENT_PAIR: [[u64; 4]; 2] = [[0, CROSS_CLIENT, 0, 0], [8, CROSS_CLIENT, 0, 0]];

/// Probe rounds the home ran after the reader's acknowledgement before the refund was
/// spendable; `u64::MAX` when it never was.
static ROUNDS_AFTER_ACK: AtomicU64 = AtomicU64::new(u64::MAX);
static ROOM_LEFT_AT_ACK: AtomicU64 = AtomicU64::new(0);
static ROOM: AtomicU64 = AtomicU64::new(0);
static BUSY_HOME: AtomicBool = AtomicBool::new(false);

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

#[repr(C)]
struct Clients {
    holders: *mut ClientH,
    park: *mut ClientH,
}

/// Takes the one holder, drops it as the last holder, acknowledges by dropping its
/// client to home, then waits until home lets it go: it never runs between the
/// acknowledgement and home's recovery.
unsafe extern "C" fn reader(c: *mut Context, out: *mut u8, input: *mut u8) -> u8 {
    // SAFETY: `input` carries home's handshake client; every handle stays owned here.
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

        let mut holder: *mut u8 = ptr::null_mut();
        let got = hirsel_core_conn_receive(c, holders.inbox, (&raw mut holder).cast(), 0, true);
        assert_eq!(got.code_and_requested, 0);
        let first_word = holder.add(8).cast::<u64>().read_unaligned();
        hirsel_core_shared_release(c, holder);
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

unsafe extern "C" fn home(c: *mut Context, out: *mut u8, _input: *mut u8) -> u8 {
    // SAFETY: root context and stack buffers stay pinned across all runtime calls.
    unsafe {
        let handshake = hirsel_core_conn_new(c, 1, 64, &cross_client_pair(), 16, 0);
        let idle = hirsel_core_conn_new(c, 1, 64, &cross_plain(8), 8, 0);
        assert!(!handshake.inbox.is_null() && !idle.inbox.is_null());
        let mut arg = handshake.client;
        let entry = SpawnEntry {
            bridge: reader,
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
        ROOM.store(room, Ordering::Relaxed);
        let mut payload = [0u64; (PAYLOAD_BYTES / 8) as usize];
        payload[0] = 0xCAFE_BABE;
        let node = hirsel_core_shared_new(
            c,
            payload.as_ptr().cast(),
            &cross_plain(PAYLOAD_BYTES),
            NODE_CHARGE,
        );
        assert!(!node.node.is_null());
        assert_eq!((*c).available(), room - NODE_CHARGE);
        let mut holder = hirsel_core_shared_share(node.node);
        let sent = hirsel_core_conn_send(c, clients.holders, (&raw mut holder).cast(), 0, true);
        assert_eq!((sent.status, sent.outcome), (0, 0));
        hirsel_core_shared_release(c, node.node);

        let busy = BUSY_HOME.load(Ordering::Relaxed);
        let mut polls = 0;
        loop {
            let mut none = Clients {
                holders: ptr::null_mut(),
                park: ptr::null_mut(),
            };
            let ack =
                hirsel_core_conn_receive(c, handshake.inbox, (&raw mut none).cast(), 0, !busy);
            if ack.code_and_requested & 0xff == CLOSED {
                break;
            }
            polls += 1;
            assert!(
                busy && polls < PROBE_ROUNDS,
                "acknowledgement never arrived"
            );
        }
        ROOM_LEFT_AT_ACK.store((*c).available(), Ordering::Relaxed);

        let mut rounds = 0;
        while (*c).available() < room && rounds < PROBE_ROUNDS {
            let mut word = 0u64;
            let _ = hirsel_core_conn_receive(c, idle.inbox, (&raw mut word).cast(), 0, false);
            rounds += 1;
        }
        assert!((*c).available() <= room, "a refund was taken twice");
        if (*c).available() == room {
            ROUNDS_AFTER_ACK.store(rounds, Ordering::Relaxed);
        }
        (*c).limit_exit();

        hirsel_core_client_drop(c, clients.park);
        hirsel_core_client_drop(c, clients.holders);
        let mut read = 0u64;
        let j: Join = hirsel_core_join(c, spawned.task, (&raw mut read).cast(), 0);
        assert_eq!((j.kind, j.status, read), (0, 0, 0xCAFE_BABE));
        hirsel_core_client_drop(c, idle.client);
        hirsel_core_inbox_drop(c, idle.inbox);
        hirsel_core_inbox_drop(c, handshake.inbox);
        out.cast::<u64>().write(0);
        0
    }
}

/// CONC-15 refund progress: a reader's last drop is recovered by a home that keeps
/// taking inputs, whether home was waiting (idle) or probing (busy) when it arrived,
/// though the reader never runs again; the reader's acknowledgement is no evidence of
/// the refund. No clock is read, so skew cannot fire anything before delivery.
#[test]
fn last_drop_refund_reaches_idle_or_busy_home_independent_of_acknowledgement() {
    let _guard = SIM_POOL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut taken_before_ack = false;
    let mut taken_after_ack = false;
    for busy in [false, true] {
        BUSY_HOME.store(busy, Ordering::Relaxed);
        for skew in [SkewMode::Off, SkewMode::Bounded, SkewMode::Adversarial] {
            for seed in 0..48u64 {
                ROUNDS_AFTER_ACK.store(u64::MAX, Ordering::Relaxed);
                let profile = SimProfile::from_seed_with_overrides(seed, None, Some(skew));
                let coord = SimCoordinator::with_profile(seed, profile);
                let run = launch_sim_with(coord, 1, 1 << 20, &|| run_root_fn(1 << 20, home))
                    .expect("launch_sim_with");
                let case = format!("busy {busy} seed {seed} {skew:?}");
                assert_eq!(run.outcome, SimRunOutcome::Exited(0), "{case}");
                let rounds = ROUNDS_AFTER_ACK.load(Ordering::Relaxed);
                assert_ne!(rounds, u64::MAX, "{case}: refund never taken");
                let (at_ack, room) = (
                    ROOM_LEFT_AT_ACK.load(Ordering::Relaxed),
                    ROOM.load(Ordering::Relaxed),
                );
                if at_ack == room {
                    taken_before_ack = true;
                    assert_eq!(rounds, 0, "{case}");
                } else {
                    taken_after_ack = true;
                    assert_eq!(at_ack + NODE_CHARGE, room, "{case}");
                    assert!(busy, "{case}: an idle home saw the ack before the refund");
                }
            }
        }
    }
    assert!(
        taken_before_ack,
        "no schedule refunded before the acknowledgement"
    );
    assert!(
        taken_after_ack,
        "no schedule delivered the acknowledgement first"
    );
}

// --- Pure idle-home wake without any other arrival ---

const NESTED_CHARGE: u64 = 40 + 8;
const IDLE_MAGIC: u64 = 0xA11C_E001_CAFE_0002;
const IDLE_HOME_INPUT_OWNERS: [[u64; 4]; 3] = [
    [0, CROSS_SHARED, 0, 0],
    [8, CROSS_CLIENT, 0, 0],
    [16, CROSS_CLIENT, 0, 0],
];

fn cross_idle_home_input() -> Cross {
    Cross {
        bytes: 24,
        owners: IDLE_HOME_INPUT_OWNERS.as_ptr(),
        count: 3,
        at: 0,
        len: 24,
    }
}

#[repr(C)]
struct IdleHomeInput {
    inner: *mut u8,
    to_reader: *mut ClientH,
    ready: *mut ClientH,
}

static IDLE_READER_OBSERVED: AtomicU64 = AtomicU64::new(0);
static IDLE_HOME_RECOVERED_WHILE_PARKED: AtomicBool = AtomicBool::new(false);

/// Receives `outer: Shared[Shared[u64]]`, drops it as the last holder, sends nothing to
/// `idle_home` or `observer`, and parks until `observer` closes `park`.
unsafe extern "C" fn idle_wake_reader(c: *mut Context, out: *mut u8, input: *mut u8) -> u8 {
    // SAFETY: `input` carries `observer`'s handshake client.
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
        // Drop handshake client before receiving `outer` so no close arrival piggybacks on drop.
        hirsel_core_client_drop(c, to_obs);

        let mut outer: *mut u8 = ptr::null_mut();
        let got = hirsel_core_conn_receive(c, holders.inbox, (&raw mut outer).cast(), 0, true);
        assert_eq!(got.code_and_requested, 0);
        let inner = outer.add(8).cast::<*mut u8>().read_unaligned();
        let val = inner.add(8).cast::<u64>().read_unaligned();
        IDLE_READER_OBSERVED.store(val, Ordering::Relaxed);

        // Final drop of `outer` must immediately publish `Body::SharedRelease(outer)` and wake
        // `idle_home` with no other arrival.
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

/// Wraps `observer`'s `inner` in `outer: Shared[Shared[u64]]`, transfers the sole holder to
/// `reader`, and parks on `gate.inbox`. Only `Body::SharedRelease(outer)` can wake it while
/// parked, which cleans `outer` and releases `inner` back to `observer`.
unsafe extern "C" fn idle_wake_home(c: *mut Context, out: *mut u8, input: *mut u8) -> u8 {
    // SAFETY: `input` carries `IdleHomeInput` owned by this helper.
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

        // Park genuinely idle: `observer` will not send on `gate` until `inner` is refunded.
        let mut wake_word = 0u64;
        let woken = hirsel_core_conn_receive(c, gate.inbox, (&raw mut wake_word).cast(), 0, true);
        assert_eq!(woken.code_and_requested, 0);
        assert_eq!(wake_word, 1);
        IDLE_HOME_RECOVERED_WHILE_PARKED.store((*c).available() == home_room, Ordering::Relaxed);
        assert_eq!((*c).available(), home_room);
        (*c).limit_exit();

        hirsel_core_inbox_drop(c, gate.inbox);
        out.cast::<u64>().write(1);
        0
    }
}

unsafe extern "C" fn idle_wake_observer(c: *mut Context, out: *mut u8, _input: *mut u8) -> u8 {
    // SAFETY: root context and stack buffers stay pinned across all runtime calls.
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
            bridge: idle_wake_reader,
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
            bridge: idle_wake_home,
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
        // `observer` still holds a live holder of `inner`, so `inner` cannot have been refunded yet.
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

        // `idle_home` is still alive and parked, so the only way `observer` recovers
        // `NESTED_CHARGE` is via `Body::SharedRelease(outer)` waking `idle_home` and
        // cascading `inner`'s release here.
        let mut rounds = 0u64;
        while (*c).available() < target_room && rounds < PROBE_ROUNDS {
            let mut word = 0u64;
            let _ = hirsel_core_conn_receive(c, idle_probe.inbox, (&raw mut word).cast(), 0, false);
            rounds += 1;
        }
        assert_eq!(
            (*c).available(),
            target_room,
            "idle home was never woken by SharedRelease to cascade inner refund"
        );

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

/// CONC-15 idle-home wake: a remote Unit's final drop immediately publishes
/// `Body::SharedRelease` and wakes a genuinely parked home without any other
/// arrival, allowing the home to clean and cascade its refund while the reader
/// never runs again.
#[test]
fn remote_last_drop_wakes_idle_home_without_other_arrivals() {
    let _guard = SIM_POOL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    for skew in [SkewMode::Off, SkewMode::Bounded, SkewMode::Adversarial] {
        for seed in 0..24u64 {
            IDLE_READER_OBSERVED.store(0, Ordering::Relaxed);
            IDLE_HOME_RECOVERED_WHILE_PARKED.store(false, Ordering::Relaxed);
            let profile = SimProfile::from_seed_with_overrides(seed, None, Some(skew));
            let coord = SimCoordinator::with_profile(seed, profile);
            let run = launch_sim_with(coord, 1, 1 << 20, &|| {
                run_root_fn(1 << 20, idle_wake_observer)
            })
            .expect("launch_sim_with");
            let case = format!("idle-wake seed {seed} {skew:?}");
            assert_eq!(run.outcome, SimRunOutcome::Exited(0), "{case}");
            assert_eq!(
                IDLE_READER_OBSERVED.load(Ordering::Relaxed),
                IDLE_MAGIC,
                "{case}"
            );
            assert!(
                IDLE_HOME_RECOVERED_WHILE_PARKED.load(Ordering::Relaxed),
                "{case}: idle home did not recover its charge while parked"
            );
        }
    }
}

// --- Helper-home exit hands surviving charges to owner/successor ---

const CLIENT_TRIPLE: [[u64; 4]; 3] = [
    [0, CROSS_CLIENT, 0, 0],
    [8, CROSS_CLIENT, 0, 0],
    [16, CROSS_CLIENT, 0, 0],
];

fn cross_client_triple() -> Cross {
    Cross {
        bytes: 24,
        owners: CLIENT_TRIPLE.as_ptr(),
        count: 3,
        at: 0,
        len: 24,
    }
}

#[repr(C)]
struct SuccessorClients {
    holders: *mut ClientH,
    release_gate: *mut ClientH,
    park: *mut ClientH,
}

static WAIT_FOR_HELPER_EXIT: AtomicBool = AtomicBool::new(true);
static SUCCESSOR_OBSERVED_RETAINED: AtomicBool = AtomicBool::new(false);

unsafe extern "C" fn successor_reader(c: *mut Context, out: *mut u8, input: *mut u8) -> u8 {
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

        if WAIT_FOR_HELPER_EXIT.load(Ordering::Relaxed) {
            let mut go = 0u64;
            let gate =
                hirsel_core_conn_receive(c, release_gate.inbox, (&raw mut go).cast(), 0, true);
            assert_eq!(gate.code_and_requested, 0);
            assert_eq!(go, 1);
        }

        // Drop the last holder after (or racing with) `helper_home` exit; `Body::SharedRelease`
        // must forward to `owner` without this reader running again.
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

unsafe extern "C" fn helper_home_exits_early(c: *mut Context, out: *mut u8, input: *mut u8) -> u8 {
    // SAFETY: `input` carries `reader`'s holders client.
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

unsafe extern "C" fn successor_owner(c: *mut Context, out: *mut u8, _input: *mut u8) -> u8 {
    // SAFETY: root context and stack buffers stay pinned across all runtime calls.
    unsafe {
        let handshake = hirsel_core_conn_new(c, 1, 64, &cross_client_triple(), 24, 0);
        let idle = hirsel_core_conn_new(c, 1, 64, &cross_plain(8), 8, 0);
        assert!(!handshake.inbox.is_null() && !idle.inbox.is_null());

        let mut reader_arg = handshake.client;
        let reader_entry = SpawnEntry {
            bridge: successor_reader,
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
            bridge: helper_home_exits_early,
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

        let wait_exit = WAIT_FOR_HELPER_EXIT.load(Ordering::Relaxed);
        if wait_exit {
            // Surviving Shared charge must be retained against owner until reader's last drop.
            assert_eq!(
                (*c).available(),
                owner_room - NODE_CHARGE,
                "owner must retain exact surviving Shared charge after helper-home exit"
            );
            SUCCESSOR_OBSERVED_RETAINED.store(true, Ordering::Relaxed);
            let mut go = 1u64;
            let sent =
                hirsel_core_conn_send(c, clients.release_gate, (&raw mut go).cast(), 0, true);
            assert_eq!((sent.status, sent.outcome), (0, 0));
        }

        let mut rounds = 0u64;
        while (*c).available() < owner_room && rounds < PROBE_ROUNDS {
            let mut word = 0u64;
            let _ = hirsel_core_conn_receive(c, idle.inbox, (&raw mut word).cast(), 0, false);
            rounds += 1;
        }
        assert!(
            (*c).available() <= owner_room,
            "forwarded SharedRelease refunded twice"
        );
        assert_eq!(
            (*c).available(),
            owner_room,
            "owner never recovered forwarded SharedRelease after helper-home exit"
        );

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

/// CONC-15 helper-home exit handover: when a helper Unit that homed a live
/// `Shared[T]` exits, its surviving charge transfers to the owner/successor,
/// and the remote reader's subsequent (or racing) final drop forwards
/// `Body::SharedRelease` to the owner without the reader running again.
#[test]
fn helper_home_exit_hands_surviving_shared_charge_to_owner() {
    let _guard = SIM_POOL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    for wait_exit in [true, false] {
        WAIT_FOR_HELPER_EXIT.store(wait_exit, Ordering::Relaxed);
        for skew in [SkewMode::Off, SkewMode::Bounded, SkewMode::Adversarial] {
            for seed in 0..24u64 {
                SUCCESSOR_OBSERVED_RETAINED.store(false, Ordering::Relaxed);
                let profile = SimProfile::from_seed_with_overrides(seed, None, Some(skew));
                let coord = SimCoordinator::with_profile(seed, profile);
                let run =
                    launch_sim_with(coord, 1, 1 << 20, &|| run_root_fn(1 << 20, successor_owner))
                        .expect("launch_sim_with");
                let case = format!("helper-exit wait={wait_exit} seed {seed} {skew:?}");
                assert_eq!(run.outcome, SimRunOutcome::Exited(0), "{case}");
                if wait_exit {
                    assert!(
                        SUCCESSOR_OBSERVED_RETAINED.load(Ordering::Relaxed),
                        "{case}: owner did not observe retained survivor charge"
                    );
                }
            }
        }
    }
}
