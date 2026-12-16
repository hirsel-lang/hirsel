//! Release-path dispatch and parked-waiter wakeups under the interleaving checker.
//!
//! Covers Issue #30: when an unrelated connection `A` owned by a unit takes its
//! last release (`client_drop` on an already-cleaned inbox, or `inbox_drop`'s
//! `clean` after the last client dropped), earlier queued `Item` arrivals on
//! the unit's port for other live inboxes `B` and `C` are drained ahead of
//! `LastRelease(A)`.
//!
//! The law:
//! - Parked waiters on `B` and `C` (stackful `conn_receive` and returnable
//!   `conn_receive_rec`) must wake and receive every queued item in exact FIFO
//!   order (both single-item and two-item-same-inbox batches) *before* `root`
//!   drops `client_B` or `client_C`.
//! - `root` parks waiting for acks from both waiters while holding `client_B`
//!   and `client_C` open, so a lost wake leaves `unit 0` parked with no
//!   pending arrivals and fails liveness (`FAIL bound` while a worker searches).
//! - Unit 0's available bytes at the end equal its available bytes at the start.

use super::{Case, PARAM, param, served};
use crate::tasks::layout::{TaskLayout, ValueLayout};
use crate::unit::atomics::AtomicU64;
use crate::unit::cross::Cross;
use crate::units_lang::{
    ClientH, InboxH, hirsel_core_client_drop, hirsel_core_conn_client, hirsel_core_conn_new,
    hirsel_core_conn_receive, hirsel_core_conn_receive_rec, hirsel_core_conn_send,
    hirsel_core_inbox_drop,
};
use crate::{Context, context, tasks::*};
use std::ptr;
use std::sync::atomic::Ordering;

/// Two items queued on `B` + one on `C`; last `client_drop(A)` triggers release.
const MODE_CLIENT_DROP_TWO: u64 = 0;
/// One item queued on `B` + one on `C`; last `client_drop(A)` triggers release.
const MODE_CLIENT_DROP_ONE: u64 = 1;
/// Two items queued on `B` + one on `C`; `inbox_drop(A)` after client drop.
const MODE_INBOX_DROP_TWO: u64 = 2;

fn plain(bytes: u64) -> Cross {
    Cross {
        bytes,
        owners: ptr::null(),
        count: 0,
        at: 0,
        len: bytes,
    }
}

fn layout(input: usize, result: usize) -> TaskLayout {
    let value = |bytes| ValueLayout {
        bytes,
        align: 8,
        logical: bytes as u64,
        clean: None,
    };
    TaskLayout {
        input: value(input),
        result: value(result),
    }
}

static PARKED_B: AtomicU64 = AtomicU64::new(0);
static PARKED_C: AtomicU64 = AtomicU64::new(0);

#[repr(C)]
struct WaiterIn {
    inbox: *mut InboxH,
    ack: *mut ClientH,
    expected_count: u64,
    first_val: u64,
    ack_id: u64,
    returnable: bool,
}

#[repr(C)]
struct WaiterArea {
    word: u64,
    phase: u64,
    child: u64,
    item: u64,
}

unsafe extern "C" fn yielder(_: *mut Context, _: *mut u8, _: *mut u8) -> u8 {
    0
}

unsafe fn join_plain(context: *mut Context, task: *mut TaskHandle) {
    let mut unit = 0u8;
    // SAFETY: the parent owns `task`.
    unsafe {
        let joined = hirsel_core_join(context, task, &raw mut unit, 0);
        assert_eq!((joined.kind, joined.status), (0, 0));
    }
}

fn mark_parked(ack_id: u64) {
    if ack_id == 1 {
        PARKED_B.store(1, Ordering::SeqCst);
    } else {
        PARKED_C.store(1, Ordering::SeqCst);
    }
}

/// Waiter task on Unit 0: parks on `inbox` (stackful or returnable `_rec`),
/// checks every item in FIFO order, sends an ack to `root` before `client`
/// closes, then waits for `Closed` to confirm no extra items appear.
unsafe extern "C" fn waiter(context: *mut Context, _: *mut u8, input: *mut u8) -> u8 {
    // SAFETY: `root` pins `WaiterIn` until this task is joined.
    unsafe {
        let spec = &*input.cast::<WaiterIn>();
        let mut local = std::mem::MaybeUninit::<WaiterArea>::zeroed();
        let a: *mut WaiterArea = if spec.returnable {
            hirsel_core_frame_record(context, size_of::<WaiterArea>() as u64).cast()
        } else {
            local.as_mut_ptr()
        };
        if (*a).word == 0 {
            (*a).phase = 0;
            (*a).child = 0;
        }
        (*a).word = 0;

        loop {
            let phase = (*a).phase;
            if phase < spec.expected_count {
                if !spec.returnable && phase == 0 {
                    mark_parked(spec.ack_id);
                }
                let out = if spec.returnable {
                    hirsel_core_conn_receive_rec(
                        context,
                        &raw mut (*a).child,
                        spec.inbox,
                        (&raw mut (*a).item).cast(),
                        1,
                    )
                } else {
                    hirsel_core_conn_receive(
                        context,
                        spec.inbox,
                        (&raw mut (*a).item).cast(),
                        1,
                        true,
                    )
                };
                if spec.returnable && (*a).child != 0 {
                    if phase == 0 {
                        mark_parked(spec.ack_id);
                    }
                    (*a).word = 1;
                    return 0;
                }
                assert_eq!(
                    out.code_and_requested, 0,
                    "waiter {} saw unexpected close before item {}",
                    spec.ack_id, phase
                );
                let expected = spec.first_val + phase * 11;
                assert_eq!(
                    (*a).item,
                    expected,
                    "waiter {} item {} out of order",
                    spec.ack_id,
                    phase
                );
            } else if phase == spec.expected_count {
                let mut ack = spec.ack_id;
                let sent =
                    hirsel_core_conn_send(context, spec.ack, (&raw mut ack).cast(), 0, false);
                assert_eq!((sent.outcome, sent.status), (0, 0));
                hirsel_core_client_drop(context, spec.ack);
            } else {
                let out = if spec.returnable {
                    hirsel_core_conn_receive_rec(
                        context,
                        &raw mut (*a).child,
                        spec.inbox,
                        (&raw mut (*a).item).cast(),
                        1,
                    )
                } else {
                    hirsel_core_conn_receive(
                        context,
                        spec.inbox,
                        (&raw mut (*a).item).cast(),
                        1,
                        true,
                    )
                };
                if spec.returnable && (*a).child != 0 {
                    (*a).word = 1;
                    return 0;
                }
                assert_ne!(
                    out.code_and_requested,
                    0,
                    "waiter {} saw extra item {}",
                    spec.ack_id,
                    (*a).item
                );
                hirsel_core_inbox_drop(context, spec.inbox);
                return 0;
            }
            (*a).phase += 1;
            (*a).child = 0;
        }
    }
}

#[repr(C)]
struct RootSpec {
    returnable: bool,
    mode: u64,
}

unsafe extern "C" fn root(context: *mut Context, _: *mut u8, input: *mut u8) -> u8 {
    // SAFETY: `run_root` pins `RootSpec` through the end of the run.
    unsafe {
        let spec = input.cast::<RootSpec>().read();
        let u64_cross = plain(8);

        let conn_a = hirsel_core_conn_new(context, 1, 64, &u64_cross, 8, 0);
        let conn_b = hirsel_core_conn_new(context, 2, 64, &u64_cross, 8, 0);
        let conn_c = hirsel_core_conn_new(context, 1, 64, &u64_cross, 8, 0);
        let ack = hirsel_core_conn_new(context, 4, 64, &u64_cross, 8, 0);
        assert!(
            !conn_a.inbox.is_null()
                && !conn_b.inbox.is_null()
                && !conn_c.inbox.is_null()
                && !ack.inbox.is_null()
        );

        // Prepare `A` for its last release: either retire `inbox_A` now (so
        // `client_drop(A)` is the last release), or drop `client_A` now (so
        // `inbox_drop(A)`'s `clean` is the last release).
        if spec.mode == MODE_INBOX_DROP_TWO {
            hirsel_core_client_drop(context, conn_a.client);
        } else {
            hirsel_core_inbox_drop(context, conn_a.inbox);
        }

        let ack_b = hirsel_core_conn_client(ack.client);
        let mut in_b = WaiterIn {
            inbox: conn_b.inbox,
            ack: ack_b,
            expected_count: if spec.mode == MODE_CLIENT_DROP_ONE {
                1
            } else {
                2
            },
            first_val: 11,
            ack_id: 1,
            returnable: spec.returnable,
        };
        let mut in_c = WaiterIn {
            inbox: conn_c.inbox,
            ack: ack.client,
            expected_count: 1,
            first_val: 33,
            ack_id: 2,
            returnable: spec.returnable,
        };
        let wl = layout(size_of::<WaiterIn>(), 0);
        let task_b =
            hirsel_core_spawn(context, 0, 64 << 10, (&raw mut in_b).cast(), waiter, wl, 0).task;
        let task_c =
            hirsel_core_spawn(context, 0, 64 << 10, (&raw mut in_c).cast(), waiter, wl, 0).task;
        assert!(!task_b.is_null() && !task_c.is_null());

        // Let both waiters run on Unit 0 and park on their empty inboxes.
        while PARKED_B.load(Ordering::SeqCst) == 0 || PARKED_C.load(Ordering::SeqCst) == 0 {
            let y =
                hirsel_core_spawn(context, 0, 0, ptr::null_mut(), yielder, layout(0, 0), 0).task;
            join_plain(context, y);
        }

        // Queue items on `B` and `C` while both waiters are parked and while
        // `root` keeps `conn_b.client` and `conn_c.client` open.
        let mut v1: u64 = 11;
        let s1 = hirsel_core_conn_send(context, conn_b.client, (&raw mut v1).cast(), 0, false);
        assert_eq!((s1.outcome, s1.status), (0, 0));
        if spec.mode != MODE_CLIENT_DROP_ONE {
            let mut v2: u64 = 22;
            let s2 = hirsel_core_conn_send(context, conn_b.client, (&raw mut v2).cast(), 0, false);
            assert_eq!((s2.outcome, s2.status), (0, 0));
        }
        let mut v3: u64 = 33;
        let s3 = hirsel_core_conn_send(context, conn_c.client, (&raw mut v3).cast(), 0, false);
        assert_eq!((s3.outcome, s3.status), (0, 0));

        // Trigger the unrelated last release of `A`, draining `B`/`C`'s queued
        // items ahead of `LastRelease(A)`.
        if spec.mode == MODE_INBOX_DROP_TWO {
            hirsel_core_inbox_drop(context, conn_a.inbox);
        } else {
            hirsel_core_client_drop(context, conn_a.client);
        }

        // Wait for both waiters to ack receipt BEFORE closing `B` or `C`.
        // A lost wake leaves `unit 0` parked with no pending arrivals (`FAIL bound`).
        let mut seen = 0u64;
        for _ in 0..2 {
            let mut who = 0u64;
            let got = hirsel_core_conn_receive(context, ack.inbox, (&raw mut who).cast(), 0, true);
            assert_eq!(got.code_and_requested, 0, "ack inbox closed early");
            seen |= 1 << who;
        }
        assert_eq!(seen, (1 << 1) | (1 << 2), "missing waiter ack");

        hirsel_core_client_drop(context, conn_b.client);
        hirsel_core_client_drop(context, conn_c.client);
        join_plain(context, task_b);
        join_plain(context, task_c);
        hirsel_core_inbox_drop(context, ack.inbox);
        0
    }
}

fn body(_: u32) -> u8 {
    PARKED_B.store(0, Ordering::SeqCst);
    PARKED_C.store(0, Ordering::SeqCst);

    let mut spec = RootSpec {
        returnable: param(0) != 0,
        mode: param(1),
    };
    super::say(format!(
        "release_wake mode={} returnable={}",
        spec.mode, spec.returnable
    ));
    let mut ctx = context::new(1 << 20);
    #[expect(clippy::unwrap_used, reason = "a check fixture fails loudly")]
    crate::causes::task_start(&mut ctx).unwrap();
    let before = ctx.available();
    // SAFETY: `spec` and `ctx` outlive `run_root`.
    let failed = unsafe {
        run_root(
            &mut ctx,
            root,
            (&raw mut spec).cast(),
            ptr::null_mut(),
            size_of::<RootSpec>(),
            0,
            SchedulerProvider::default(),
        )
    };
    assert_eq!(failed, 0);
    assert_eq!(
        ctx.available(),
        before,
        "unit 0 leaked bytes across release"
    );
    served(0, "parked waiters woke and received all items in order");
    0
}

pub(super) const CASE: Case = Case {
    name: "release_wakes_parked_waiters",
    workers: 2,
    units: 1,
    body,
    producers: &[],
    goals: 0b1,
    params: |r| {
        PARAM[0].store(r(0, 1), Ordering::Relaxed); // 0 = stackful, 1 = returnable
        PARAM[1].store(r(0, 2), Ordering::Relaxed); // 0 = client_drop 2-item, 1 = client_drop 1-item, 2 = inbox_drop 2-item
    },
    pct: None,
};
