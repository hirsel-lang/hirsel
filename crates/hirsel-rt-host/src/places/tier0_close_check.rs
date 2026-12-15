//! Synthetic-fixture laws for Tier 0 link bidirectional close-progress and clean run
//! teardown. Strictly scoped to Tier 0 (`carrier::meet`); never activates Tier 1
//! `UnixStream` carriers or pump threads.
use super::{
    Call, carrier, hirsel_core_place_link_close, hirsel_core_place_link_recv,
    hirsel_core_place_link_send,
    tier0_accounting_check::{make_config, start_binding},
    wire_check::{
        buf_bytes, empty_buf, sync_provider, test_abort, test_deliver, test_issue, test_wait, view,
    },
};
use crate::provider::PLACES_CALL;
use hirsel_core_ids::launch::{GrantKind, Metadata};
use hirsel_rt_kernel::{
    Context,
    entry::Grant,
    provider::{IoError, Outcome, Provider, Request, STEP_DONE, STEP_PENDING, Step},
};
use std::{
    sync::{Condvar, Mutex},
    time::{Duration, Instant},
};

struct ParkLatch {
    parked: Mutex<bool>,
    changed: Condvar,
}

impl ParkLatch {
    fn new() -> Self {
        Self {
            parked: Mutex::new(false),
            changed: Condvar::new(),
        }
    }

    fn mark(&self) {
        let mut guard = self
            .parked
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *guard = true;
        self.changed.notify_all();
    }

    fn wait(&self) {
        let mut guard = self
            .parked
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let deadline = Instant::now() + Duration::from_secs(5);
        while !*guard {
            let now = Instant::now();
            assert!(now < deadline, "Tier 0 op did not park before deadline");
            let (next, _) = self
                .changed
                .wait_timeout(guard, deadline - now)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard = next;
        }
    }
}

unsafe extern "C" fn latch_issue(state: *mut u8, request: *mut Request, token: u64) -> Step {
    if unsafe { (*request).operation } != PLACES_CALL {
        return unsafe { test_issue(state, request, token) };
    }
    let mut step = unsafe { super::issue(&mut *request, token) };
    let mut marked = false;
    while step.kind == STEP_PENDING {
        if !marked && !state.is_null() {
            unsafe { &*state.cast::<ParkLatch>() }.mark();
            marked = true;
        }
        let Some(completion) = (unsafe { &*(*request).path.cast::<Call>() })
            .pending
            .as_ref()
            .map(|(c, _)| c.clone())
        else {
            return Step {
                kind: STEP_DONE,
                outcome: Outcome {
                    error: IoError::from_errno(libc::EIO),
                    ..Outcome::default()
                },
                deadline_ns: 0,
            };
        };
        let mut ready = false;
        for _ in 0..1000 {
            if completion
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .1
                .is_some()
            {
                ready = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        if !ready {
            return Step {
                kind: STEP_DONE,
                outcome: Outcome {
                    error: IoError::from_errno(libc::ETIMEDOUT),
                    ..Outcome::default()
                },
                deadline_ns: 0,
            };
        }
        step = unsafe { super::step(&mut *request, token, false) };
    }
    step
}

fn latch_provider(latch: &ParkLatch) -> Provider {
    Provider {
        state: std::ptr::from_ref(latch).cast_mut().cast(),
        wait: test_wait,
        issue: latch_issue,
        resume: latch_issue,
        abort: test_abort,
        deliver: test_deliver,
    }
}

/// Bidirectional close-progress and clean run teardown on Tier 0 links:
/// - Half-closing IN wakes a peer parked on `send` with `Gone (3)` while preserving the
///   reverse direction and keeping the closer's charge until its second half closes.
/// - Half-closing OUT drains queued frames then wakes a peer parked on `recv` with `Gone (3)`,
///   freeing the slot and refunding the closer's charge once both halves close even while the
///   peer stays open.
/// - Tested symmetrically in both opener -> holder and holder -> opener orientations.
/// - Dropping a run's `Binding`/`Service` cleanly tears down all active Tier 0 ends, wakes
///   peers parked on `send` and `recv` with `Gone`, withdraws unmet tokens, leaves zero pump
///   threads, and refunds every `ChargeCell` synchronously before limits retire.
#[expect(
    clippy::unwrap_used,
    reason = "a unit check stops at the first broken close-progress or teardown law"
)]
pub fn check_tier0_bidirectional_close_progress_and_teardown() -> std::io::Result<()> {
    use hirsel_rt_kernel::funding::charge::{Charge, ChargeCell};

    const ROOM: u64 = 64;
    let paid = carrier::carrier_room(ROOM).unwrap();
    let sync = sync_provider();
    let launch = Metadata::source("test", 1, false).with_serving_generation(1);

    let (binding_a, _peer_a) = start_binding()?;
    let (binding_b, _peer_b) = start_binding()?;
    let grants_a = [Grant {
        kind: GrantKind::Places as u8,
        provider: &raw const sync,
        handle: binding_a.places[0].handle(),
        terminal: false,
    }];
    let grants_b = [Grant {
        kind: GrantKind::Places as u8,
        provider: &raw const sync,
        handle: binding_b.places[0].handle(),
        terminal: false,
    }];
    let cfg_a = make_config(1 << 20, &sync, &grants_a, &launch);
    let cfg_b = make_config(1 << 20, &sync, &grants_b, &launch);
    let mut ctx_a = hirsel_rt_kernel::context::new(1 << 20);
    ctx_a.run = &raw const cfg_a;
    let mut ctx_b = hirsel_rt_kernel::context::new(1 << 20);
    ctx_b.run = &raw const cfg_b;

    let pay_end = |ctx: &mut Context| -> std::sync::Arc<ChargeCell> {
        let payer = unsafe { ctx.current.payer() };
        payer.admit(Some(paid)).unwrap();
        ChargeCell::new(Charge::new(payer, paid))
    };

    // Test both orientations: (opener=A, holder=B) and (opener=B, holder=A).
    for (opener_is_a, token) in [(true, *b"bidir-close-ab!!"), (false, *b"bidir-close-ba!!")] {
        let cell_a = pay_end(&mut ctx_a);
        let cell_b = pay_end(&mut ctx_b);
        let weak_a = std::sync::Arc::downgrade(&cell_a);
        let weak_b = std::sync::Arc::downgrade(&cell_b);
        let end_a = carrier::meet(
            token,
            opener_is_a,
            carrier::Room {
                bytes: ROOM,
                paid: Some(cell_a),
            },
        );
        let end_b = carrier::meet(
            token,
            !opener_is_a,
            carrier::Room {
                bytes: ROOM,
                paid: Some(cell_b),
            },
        );
        let ord_a = binding_a.places[0].service.bind(end_a);
        let ord_b = binding_b.places[0].service.bind(end_b);
        assert_eq!(binding_a.places[0].service.pump_count(), 0);
        assert_eq!(binding_b.places[0].service.pump_count(), 0);

        // Fill A -> B to ROOM (64 B), then park a second send from A while B closes IN.
        let full = vec![0x55; ROOM as usize];
        let full_v = view(&full);
        assert_eq!(
            unsafe { hirsel_core_place_link_send(&raw mut ctx_a, ord_a, &raw const full_v, 0) }
                .value,
            0
        );

        let send_latch = ParkLatch::new();
        let recv_latch = ParkLatch::new();
        let handle_a = binding_a.places[0].handle();
        std::thread::scope(|scope| {
            let parked_sender = scope.spawn(|| {
                let prov = latch_provider(&send_latch);
                let g = [Grant {
                    kind: GrantKind::Places as u8,
                    provider: &raw const prov,
                    handle: handle_a,
                    terminal: false,
                }];
                let c = make_config(1 << 20, &prov, &g, &launch);
                let mut tctx = hirsel_rt_kernel::context::new(1 << 20);
                tctx.run = &raw const c;
                let second = vec![0x66; ROOM as usize];
                let v = view(&second);
                unsafe { hirsel_core_place_link_send(&raw mut tctx, ord_a, &raw const v, 0) }
            });

            send_latch.wait();
            // B closes IN (mask = 1): A's parked send must wake with Gone (3); B's charge stays held.
            let b_before_close_in = ctx_b.available();
            assert_eq!(
                unsafe { hirsel_core_place_link_close(&raw mut ctx_b, ord_b, 1, 0) }.value,
                0
            );
            let woke_send = parked_sender.join().unwrap();
            assert_eq!(
                (woke_send.status, woke_send.error, woke_send.value),
                (0, IoError::OK, 3),
                "peer CLOSE_IN must wake parked send with Gone"
            );
            assert!(binding_b.places[0].service.has_link(ord_b));
            assert!(weak_b.upgrade().is_some());
            assert_eq!(ctx_b.available(), b_before_close_in);

            // Reverse direction B -> A is still open.
            let rev = view(b"rev-still-open");
            assert_eq!(
                unsafe { hirsel_core_place_link_send(&raw mut ctx_b, ord_b, &raw const rev, 0) }
                    .value,
                0
            );
            let mut got_rev = empty_buf();
            assert_eq!(
                unsafe { hirsel_core_place_link_recv(&raw mut ctx_a, ord_a, &raw mut got_rev, 0) }
                    .value,
                0
            );
            assert_eq!(buf_bytes(&got_rev), b"rev-still-open");

            // Park A on recv, then B closes OUT (mask = 2) -> both halves closed on B!
            let parked_recver = scope.spawn(|| {
                let prov = latch_provider(&recv_latch);
                let g = [Grant {
                    kind: GrantKind::Places as u8,
                    provider: &raw const prov,
                    handle: handle_a,
                    terminal: false,
                }];
                let c = make_config(1 << 20, &prov, &g, &launch);
                let mut tctx = hirsel_rt_kernel::context::new(1 << 20);
                tctx.run = &raw const c;
                let mut buf = empty_buf();
                unsafe { hirsel_core_place_link_recv(&raw mut tctx, ord_a, &raw mut buf, 0) }
            });

            recv_latch.wait();
            assert_eq!(
                unsafe { hirsel_core_place_link_close(&raw mut ctx_b, ord_b, 2, 0) }.value,
                0
            );
            let woke_recv = parked_recver.join().unwrap();
            assert_eq!(
                (woke_recv.status, woke_recv.error, woke_recv.value),
                (0, IoError::OK, 3),
                "peer CLOSE_OUT must wake parked recv with Gone"
            );
        });

        // B closed both halves: B's slot freed and charge refunded immediately, while A stays charged.
        assert!(!binding_b.places[0].service.has_link(ord_b));
        assert!(weak_b.upgrade().is_none());
        assert!(binding_a.places[0].service.has_link(ord_a));
        assert!(weak_a.upgrade().is_some());

        // A closes OUT then IN: charge held after OUT, refunded immediately after IN.
        let a_before_close = ctx_a.available();
        assert_eq!(
            unsafe { hirsel_core_place_link_close(&raw mut ctx_a, ord_a, 2, 0) }.value,
            0
        );
        assert!(weak_a.upgrade().is_some());
        assert_eq!(ctx_a.available(), a_before_close);
        assert_eq!(
            unsafe { hirsel_core_place_link_close(&raw mut ctx_a, ord_a, 1, 0) }.value,
            0
        );
        assert!(!binding_a.places[0].service.has_link(ord_a));
        assert!(weak_a.upgrade().is_none());
        assert_eq!(ctx_a.available(), a_before_close + paid);
    }

    // Run teardown: active Tier 0 links with queued frames, peer parked on recv, peer parked on
    // send, and an unmet Tier 0 link in MEETINGS. Dropping Run A's Binding must synchronously
    // refund every charge in Run A, wake both parked threads in Run B with Gone, and withdraw
    // the unmet token — with zero pump threads and zero hung threads.
    let base_a = ctx_a.available();
    let base_b = ctx_b.available();

    let (t_recv, t_send, t_unmet) = (
        *b"teardown-recv!!!",
        *b"teardown-send!!!",
        *b"teardown-unmet!!",
    );
    let mut weaks_a = Vec::new();
    let mut weaks_b = Vec::new();

    let mut mk_pair = |tok: [u8; 16]| -> (u64, u64) {
        let ca = pay_end(&mut ctx_a);
        let cb = pay_end(&mut ctx_b);
        weaks_a.push(std::sync::Arc::downgrade(&ca));
        weaks_b.push(std::sync::Arc::downgrade(&cb));
        let ea = carrier::meet(
            tok,
            true,
            carrier::Room {
                bytes: ROOM,
                paid: Some(ca),
            },
        );
        let eb = carrier::meet(
            tok,
            false,
            carrier::Room {
                bytes: ROOM,
                paid: Some(cb),
            },
        );
        (
            binding_a.places[0].service.bind(ea),
            binding_b.places[0].service.bind(eb),
        )
    };

    let (_a_recv, b_recv) = mk_pair(t_recv);
    let (_a_send, b_send) = mk_pair(t_send);
    let c_unmet = pay_end(&mut ctx_a);
    weaks_a.push(std::sync::Arc::downgrade(&c_unmet));
    let _a_unmet = binding_a.places[0].service.bind(carrier::meet(
        t_unmet,
        true,
        carrier::Room {
            bytes: ROOM,
            paid: Some(c_unmet),
        },
    ));
    assert_eq!(binding_a.places[0].service.pump_count(), 0);
    assert_eq!(binding_b.places[0].service.pump_count(), 0);

    // Fill B -> A on `b_send` so a second send from B parks.
    let full = vec![0x77; ROOM as usize];
    let full_v = view(&full);
    assert_eq!(
        unsafe { hirsel_core_place_link_send(&raw mut ctx_b, b_send, &raw const full_v, 0) }.value,
        0
    );

    let recv_latch = ParkLatch::new();
    let send_latch = ParkLatch::new();
    let handle_b = binding_b.places[0].handle();
    std::thread::scope(|scope| {
        let b_recver = scope.spawn(|| {
            let prov = latch_provider(&recv_latch);
            let g = [Grant {
                kind: GrantKind::Places as u8,
                provider: &raw const prov,
                handle: handle_b,
                terminal: false,
            }];
            let c = make_config(1 << 20, &prov, &g, &launch);
            let mut tctx = hirsel_rt_kernel::context::new(1 << 20);
            tctx.run = &raw const c;
            let mut buf = empty_buf();
            unsafe { hirsel_core_place_link_recv(&raw mut tctx, b_recv, &raw mut buf, 0) }
        });
        let b_sender = scope.spawn(|| {
            let prov = latch_provider(&send_latch);
            let g = [Grant {
                kind: GrantKind::Places as u8,
                provider: &raw const prov,
                handle: handle_b,
                terminal: false,
            }];
            let c = make_config(1 << 20, &prov, &g, &launch);
            let mut tctx = hirsel_rt_kernel::context::new(1 << 20);
            tctx.run = &raw const c;
            let second = vec![0x88; ROOM as usize];
            let v = view(&second);
            unsafe { hirsel_core_place_link_send(&raw mut tctx, b_send, &raw const v, 0) }
        });

        recv_latch.wait();
        send_latch.wait();

        // Drop Run A's Binding while Run B has threads parked on both recv and send.
        drop(binding_a);

        // Every Run A charge must be refunded synchronously before Run A's limits retire.
        assert!(
            weaks_a.iter().all(|w| w.upgrade().is_none()),
            "Run A teardown leaked a Tier 0 ChargeCell"
        );
        assert_eq!(
            ctx_a.available(),
            base_a,
            "Run A teardown did not restore exact payer balance"
        );

        let r_out = b_recver.join().unwrap();
        let s_out = b_sender.join().unwrap();
        assert_eq!(
            (r_out.status, r_out.error, r_out.value),
            (0, IoError::OK, 3),
            "Run A teardown must wake peer parked on recv with Gone"
        );
        assert_eq!(
            (s_out.status, s_out.error, s_out.value),
            (0, IoError::OK, 3),
            "Run A teardown must wake peer parked on send with Gone"
        );
    });

    // Unmet token from Run A was withdrawn on teardown.
    let late_unmet = carrier::meet(t_unmet, false, carrier::Room::unpaid(ROOM));
    assert!(matches!(
        late_unmet.inbound.take(|| super::link::Waiter {
            completion: super::Completion::new(),
            token: 0,
        }),
        carrier::Taken::Closed
    ));

    // Drop Run B's Binding: every Run B charge refunded synchronously.
    drop(binding_b);
    assert!(
        weaks_b.iter().all(|w| w.upgrade().is_none()),
        "Run B teardown leaked a Tier 0 ChargeCell"
    );
    assert_eq!(
        ctx_b.available(),
        base_b,
        "Run B teardown did not restore exact payer balance"
    );
    Ok(())
}
