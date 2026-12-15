//! Synthetic-fixture laws for Tier 0 link ordinary-memory accounting and bidirectional
//! close-progress. Strictly scoped to Tier 0 (`Carrier::Tier0` / `carrier::meet`); never
//! activates Tier 1 `UnixStream` carriers or pump threads.
use super::{
    Binding, Slot, carrier, hirsel_core_place_link_accept, hirsel_core_place_link_close,
    hirsel_core_place_link_open, hirsel_core_place_link_recv, hirsel_core_place_link_send,
    wire_check::{
        buf_bytes, empty_buf, nop_diag, sync_provider, test_abort, test_deliver, test_issue,
        test_wait, view,
    },
};
use crate::{net::RulesStorage, provider::PLACES_CALL};
use hirsel_core_ids::launch::{
    GrantKind, Metadata,
    exchange::{self, Carrier, Exchange, LinkKind, LinkPolicy, LinkSource, Message, SourceWindow},
};
use hirsel_core_net::NetGrant;
use hirsel_rt_kernel::{
    Context,
    entry::Grant,
    process::Config,
    provider::{IoError, Outcome, Provider, Request, STEP_DONE, STEP_PENDING, Step},
    run_stop::{Execution, ExecutionScope},
    tasks::SchedulerProvider,
};
use std::{
    io::{Read, Write},
    num::NonZeroU64,
    os::unix::net::UnixStream,
    sync::atomic::{AtomicU64, Ordering},
};

const BIRTH: [u8; 41] = [b'c'; 41];
const WS_BASE: &[u8] = b"ws://127.0.0.1:8080/place/x/hirsel";

fn encode_exchange(id: u64, message: Message<'_>) -> Vec<u8> {
    #[expect(clippy::unwrap_used, reason = "unit check builds canonical frames")]
    Exchange {
        id: NonZeroU64::new(id).unwrap(),
        message,
    }
    .encode()
    .unwrap()
}

fn read_exchange(peer: &mut UnixStream) -> std::io::Result<(u8, u64)> {
    let mut word = [0; 8];
    peer.read_exact(&mut word)?;
    let mut body = vec![0; u64::from_le_bytes(word) as usize];
    peer.read_exact(&mut body)?;
    let decoded = Exchange::decode(&body).ok_or(std::io::ErrorKind::InvalidData)?;
    Ok((body[0], decoded.id.get()))
}

fn tier0_open_reply(registration: u64, token: [u8; 16]) -> Vec<u8> {
    let mut reply = Vec::with_capacity(2 + 8 + 16);
    reply.extend_from_slice(&[0u8, 1]);
    reply.extend_from_slice(&registration.to_le_bytes());
    reply.extend_from_slice(&token);
    reply
}

fn tier0_offer(id: u64, registration: u64, token: [u8; 16]) -> Vec<u8> {
    encode_exchange(
        id,
        Message::Offer {
            kind: LinkKind::Wire,
            carrier: Carrier::Tier0(token),
            registration,
            source: LinkSource::Child(&BIRTH),
        },
    )
}

pub(super) fn make_config(
    root_limit: u64,
    provider: &Provider,
    grants: &[Grant],
    launch: &Metadata,
) -> Config {
    Config {
        root_limit,
        args: std::ptr::null(),
        args_len: 0,
        grants: std::ptr::null(),
        grants_len: 0,
        provider: std::ptr::from_ref(provider),
        state: std::ptr::null_mut(),
        diagnostic: nop_diag,
        describe: None,
        scheduler: SchedulerProvider::default(),
        stop_fd: -1,
        capabilities: grants.as_ptr(),
        capabilities_len: grants.len(),
        close_grants: None,
        launch: std::ptr::from_ref(launch),
        describe_output: None,
    }
}

pub(super) fn start_binding() -> std::io::Result<(Binding, UnixStream)> {
    let (client, peer) = UnixStream::pair()?;
    let binding = Binding::start(
        client,
        vec![(0, Slot::Manager)],
        false,
        SourceWindow::DEFAULT,
        None,
    )
    .map_err(std::io::Error::other)?;
    Ok((binding, peer))
}

fn net_rules() -> RulesStorage {
    #[expect(clippy::unwrap_used, reason = "canonical Connect rule")]
    let grant = NetGrant::parse(["Connect 127.0.0.1/32 8080-8080"]).unwrap();
    RulesStorage::new(grant.rules)
}

fn grants_for(provider: &Provider, binding: &Binding, net: &RulesStorage) -> [Grant; 3] {
    [
        Grant {
            kind: GrantKind::Places as u8,
            provider: std::ptr::from_ref(provider),
            handle: binding.places[0].handle(),
            terminal: false,
        },
        Grant {
            kind: GrantKind::Net as u8,
            provider: std::ptr::from_ref(provider),
            handle: net.handle(),
            terminal: false,
        },
        Grant {
            kind: GrantKind::Dir as u8,
            provider,
            handle: 0,
            terminal: false,
        },
    ]
}

fn open_target(policy: LinkPolicy) -> Vec<u8> {
    let mut target = Vec::with_capacity(BIRTH.len() + 1);
    target.extend_from_slice(&BIRTH);
    target.push(policy as u8);
    target
}

/// Exact `2*room + slot overhead` ordinary-memory accounting on Tier 0 links:
/// - Formula boundary and overflow checks (`carrier_room`).
/// - `LinkPolicy::Public` takes zero charge.
/// - Separate opener/holder payers each pay `2*own_room + SLOT_OVERHEAD` and refund it on
///   close; asymmetric rooms narrow both shared queues to `min(room_a, room_b)`.
/// - Exact off-by-one capacity refusal before any launcher traffic.
/// - Zero Tier 1 pump threads created.
#[expect(
    clippy::unwrap_used,
    reason = "a unit check stops at the first broken accounting law"
)]
pub fn check_tier0_ordinary_memory_accounting() -> std::io::Result<()> {
    assert_eq!(
        carrier::SLOT_OVERHEAD,
        2 * 256 * size_of::<Vec<u8>>() as u64
    );
    assert_eq!(carrier::SLOT_OVERHEAD, 12_288);
    for room in [0u64, 64, 4096, 65_536] {
        assert_eq!(carrier::carrier_room(room), Some(2 * room + 12_288));
    }
    assert_eq!(carrier::carrier_room(u64::MAX / 2), None);
    assert_eq!(carrier::carrier_room(u64::MAX / 2 + 1), None);
    assert_eq!(carrier::carrier_room(u64::MAX), None);

    let provider = sync_provider();
    let (opener_binding, mut opener_peer) = start_binding()?;
    let (holder_binding, mut holder_peer) = start_binding()?;
    let net = net_rules();
    let launch = Metadata::source("test", 1, false).with_serving_generation(1);

    let opener_grants = grants_for(&provider, &opener_binding, &net);
    let holder_grants = grants_for(&provider, &holder_binding, &net);
    let opener_cfg = make_config(1 << 20, &provider, &opener_grants, &launch);
    let holder_cfg = make_config(1 << 20, &provider, &holder_grants, &launch);
    let mut opener_ctx = hirsel_rt_kernel::context::new(1 << 20);
    opener_ctx.run = &raw const opener_cfg;
    let execution = Execution::contained();
    let _scope = unsafe { ExecutionScope::enter(&execution) };
    let mut holder_ctx = hirsel_rt_kernel::context::new(1 << 20);
    holder_ctx.run = &raw const holder_cfg;
    let entry = unsafe { super::wire_check::link_entry(&execution, &holder_ctx) }?;

    let token = *b"t0-acct-narrow!!";
    let server = std::thread::spawn(move || -> std::io::Result<()> {
        // 1. Public-only policy open -> Public answer.
        let (op, id) = read_exchange(&mut opener_peer)?;
        assert_eq!(op, exchange::LINK);
        opener_peer.write_all(&encode_exchange(id, Message::Answer(&[0, 0])))?;

        // 2. SamePack Tier 0 open + matching holder offer.
        let (op, id) = read_exchange(&mut opener_peer)?;
        assert_eq!(op, exchange::LINK);
        holder_peer.write_all(&tier0_offer(1, 501, token))?;
        opener_peer.write_all(&encode_exchange(
            id,
            Message::Answer(&tier0_open_reply(501, token)),
        ))?;
        Ok(())
    });

    // Public policy never charges `2*room + SLOT_OVERHEAD`, even for a huge `room`.
    let before_public = opener_ctx.available();
    let pub_target = open_target(LinkPolicy::Public);
    let (p, b) = (view(&pub_target), view(WS_BASE));
    let mut out = empty_buf();
    let outcome = unsafe {
        hirsel_core_place_link_open(
            &raw mut opener_ctx,
            1,
            2,
            &raw const p,
            &raw const b,
            1u64 << 30,
            &raw mut out,
            0,
        )
    };
    assert_eq!(
        (outcome.status, outcome.error, outcome.value),
        (0, IoError::OK, 1)
    );
    assert_eq!(opener_ctx.available(), before_public);

    // Off-by-one capacity refusal before touching the launcher stream.
    let exact_room_over = (opener_ctx.available() - carrier::SLOT_OVERHEAD) / 2 + 1;
    let same_pack = open_target(LinkPolicy::SamePack);
    let (p, b) = (view(&same_pack), view(WS_BASE));
    let mut refused_out = empty_buf();
    let refused = unsafe {
        hirsel_core_place_link_open(
            &raw mut opener_ctx,
            1,
            2,
            &raw const p,
            &raw const b,
            exact_room_over,
            &raw mut refused_out,
            0,
        )
    };
    assert_eq!(refused.error, IoError { tag: 1, code: 0 });
    assert_eq!(
        refused.value,
        carrier::carrier_room(exact_room_over).unwrap()
    );
    assert_eq!(opener_ctx.available(), before_public);

    // Asymmetric Tier 0 pair: opener room = 1024, holder room = 256.
    const ROOM_OPENER: u64 = 1024;
    const ROOM_HOLDER: u64 = 256;
    let paid_opener = carrier::carrier_room(ROOM_OPENER).unwrap();
    let paid_holder = carrier::carrier_room(ROOM_HOLDER).unwrap();

    let opener_before = opener_ctx.available();
    let mut open_out = empty_buf();
    let opened = unsafe {
        hirsel_core_place_link_open(
            &raw mut opener_ctx,
            1,
            2,
            &raw const p,
            &raw const b,
            ROOM_OPENER,
            &raw mut open_out,
            0,
        )
    };
    assert_eq!(
        (opened.status, opened.error, opened.value),
        (0, IoError::OK, 0)
    );
    let open_reply_charge = hirsel_core_layout::charge::seq(open_out.len as u64, 1).unwrap();
    assert_eq!(
        opener_ctx.available(),
        opener_before - paid_opener - open_reply_charge,
        "opener must charge exactly 2*room + SLOT_OVERHEAD plus reply buffer"
    );
    let ord_opener = u64::from_le_bytes(buf_bytes(&open_out)[..8].try_into().unwrap());

    let holder_before = holder_ctx.available();
    let mut acc_out = empty_buf();
    let accepted = unsafe {
        hirsel_core_place_link_accept(&raw mut holder_ctx, entry, ROOM_HOLDER, &raw mut acc_out, 0)
    };
    assert_eq!(
        (accepted.status, accepted.error, accepted.value),
        (0, IoError::OK, 0)
    );
    let acc_reply_charge = hirsel_core_layout::charge::seq(acc_out.len as u64, 1).unwrap();
    assert_eq!(
        holder_ctx.available(),
        holder_before - paid_holder - acc_reply_charge,
        "holder must charge exactly 2*room + SLOT_OVERHEAD plus reply buffer"
    );
    let ord_holder = u64::from_le_bytes(buf_bytes(&acc_out)[..8].try_into().unwrap());

    // Strictly Tier 0: zero pump threads on either service.
    assert_eq!(opener_binding.places[0].service.pump_count(), 0);
    assert_eq!(holder_binding.places[0].service.pump_count(), 0);

    // Narrowed room = min(1024, 256) = 256 in both directions.
    let over_narrow = vec![0xAB; (ROOM_HOLDER + 1) as usize];
    let over_view = view(&over_narrow);
    assert_eq!(
        unsafe {
            hirsel_core_place_link_send(&raw mut opener_ctx, ord_opener, &raw const over_view, 0)
        }
        .value,
        21
    );
    assert_eq!(
        unsafe {
            hirsel_core_place_link_send(&raw mut holder_ctx, ord_holder, &raw const over_view, 0)
        }
        .value,
        21
    );

    let fit_a = vec![0x11; ROOM_HOLDER as usize];
    let fit_b = vec![0x22; ROOM_HOLDER as usize];
    let (va, vb) = (view(&fit_a), view(&fit_b));
    assert_eq!(
        unsafe { hirsel_core_place_link_send(&raw mut opener_ctx, ord_opener, &raw const va, 0) }
            .value,
        0
    );
    assert_eq!(
        unsafe { hirsel_core_place_link_send(&raw mut holder_ctx, ord_holder, &raw const vb, 0) }
            .value,
        0
    );
    let end_opener = opener_binding.places[0].service.end(ord_opener).unwrap();
    let end_holder = holder_binding.places[0].service.end(ord_holder).unwrap();
    assert_eq!(end_opener.outbound.used(), ROOM_HOLDER);
    assert_eq!(end_holder.outbound.used(), ROOM_HOLDER);

    let (mut got_b, mut got_a) = (empty_buf(), empty_buf());
    assert_eq!(
        unsafe { hirsel_core_place_link_recv(&raw mut holder_ctx, ord_holder, &raw mut got_b, 0) }
            .value,
        0
    );
    assert_eq!(buf_bytes(&got_b), fit_a.as_slice());
    assert_eq!(
        unsafe { hirsel_core_place_link_recv(&raw mut opener_ctx, ord_opener, &raw mut got_a, 0) }
            .value,
        0
    );
    assert_eq!(buf_bytes(&got_a), fit_b.as_slice());
    assert_eq!(end_opener.outbound.used(), 0);
    assert_eq!(end_holder.outbound.used(), 0);
    drop(end_opener);
    drop(end_holder);

    // Closing each side refunds its exact `2*own_room + SLOT_OVERHEAD` immediately.
    let opener_linked = opener_ctx.available();
    assert_eq!(
        unsafe { hirsel_core_place_link_close(&raw mut opener_ctx, ord_opener, 3, 0) }.value,
        0
    );
    assert_eq!(
        opener_ctx.available(),
        opener_linked + paid_opener,
        "opener close must refund exact paid charge"
    );

    let holder_linked = holder_ctx.available();
    assert_eq!(
        unsafe { hirsel_core_place_link_close(&raw mut holder_ctx, ord_holder, 3, 0) }.value,
        0
    );
    assert_eq!(
        holder_ctx.available(),
        holder_linked + paid_holder,
        "holder close must refund exact paid charge"
    );

    #[expect(
        clippy::disallowed_methods,
        reason = "unit check joins its peer thread"
    )]
    server
        .join()
        .map_err(|_| std::io::Error::other("peer thread panicked"))??;
    Ok(())
}

struct CancelProbe {
    ctx: *const Context,
    observed_while_pending: AtomicU64,
}

unsafe extern "C" fn cancel_on_pending_issue(
    state: *mut u8,
    request: *mut Request,
    token: u64,
) -> Step {
    if unsafe { (*request).operation } != PLACES_CALL {
        return unsafe { test_issue(state, request, token) };
    }
    let step = unsafe { super::issue(&mut *request, token) };
    if step.kind == STEP_PENDING {
        let probe = unsafe { &*state.cast::<CancelProbe>() };
        let avail = unsafe { (*probe.ctx).available() };
        probe.observed_while_pending.store(avail, Ordering::Release);
        let outcome = unsafe { super::abort(&mut *request) };
        return Step {
            kind: STEP_DONE,
            outcome,
            deadline_ns: 0,
        };
    }
    step
}

fn cancelling_provider(probe: &CancelProbe) -> Provider {
    Provider {
        state: std::ptr::from_ref(probe).cast_mut().cast(),
        wait: test_wait,
        issue: cancel_on_pending_issue,
        resume: cancel_on_pending_issue,
        abort: test_abort,
        deliver: test_deliver,
    }
}

/// Payer release on refusal, cancellation, and reply-install capacity failure in both
/// `places.wire` (open) and `places.accept`, strictly on Tier 0.
#[expect(
    clippy::unwrap_used,
    reason = "a unit check stops at the first broken refusal/cancel refund law"
)]
pub fn check_tier0_payer_release_on_refusal_and_cancel() -> std::io::Result<()> {
    const ROOM: u64 = 512;
    let paid = carrier::carrier_room(ROOM).unwrap();
    let net = net_rules();
    let launch = Metadata::source("test", 1, false).with_serving_generation(1);
    let same_pack = open_target(LinkPolicy::SamePack);

    // 1. Cancellation while `open` is in flight and while `accept` is parked:
    //    charge is held while pending, then immediately refunded on `Outcome::CANCELLED`.
    {
        let (binding, mut peer) = start_binding()?;
        let execution = Execution::contained();
        let _scope = unsafe { ExecutionScope::enter(&execution) };
        let mut ctx = hirsel_rt_kernel::context::new(1 << 20);
        let probe = CancelProbe {
            ctx: &raw const ctx,
            observed_while_pending: AtomicU64::new(u64::MAX),
        };
        let cancel_prov = cancelling_provider(&probe);
        let grants = grants_for(&cancel_prov, &binding, &net);
        let cfg = make_config(1 << 20, &cancel_prov, &grants, &launch);
        ctx.run = &raw const cfg;
        let entry = unsafe { super::wire_check::link_entry(&execution, &ctx) }?;

        let before = ctx.available();
        let (p, b) = (view(&same_pack), view(WS_BASE));
        let mut out = empty_buf();
        let cancelled = unsafe {
            hirsel_core_place_link_open(
                &raw mut ctx,
                1,
                2,
                &raw const p,
                &raw const b,
                ROOM,
                &raw mut out,
                0,
            )
        };
        assert_eq!(cancelled.status, Outcome::CANCELLED.status);
        assert_eq!(
            probe.observed_while_pending.load(Ordering::Acquire),
            before - paid,
            "open must hold 2*room + SLOT_OVERHEAD while in flight"
        );
        assert_eq!(
            ctx.available(),
            before,
            "cancelled open must immediately refund its charge"
        );
        assert_eq!(binding.places[0].service.link_count(), 0);

        // Cancelled parked accept: holds charge while parked, refunds immediately on cancel,
        // and unparks acceptor so a subsequent accept does not see Busy.
        probe
            .observed_while_pending
            .store(u64::MAX, Ordering::Release);
        let mut acc_out = empty_buf();
        let cancelled_acc = unsafe {
            hirsel_core_place_link_accept(&raw mut ctx, entry, ROOM, &raw mut acc_out, 0)
        };
        assert_eq!(cancelled_acc.status, Outcome::CANCELLED.status);
        assert_eq!(
            probe.observed_while_pending.load(Ordering::Acquire),
            before - paid,
            "parked accept must hold 2*room + SLOT_OVERHEAD while waiting"
        );
        assert_eq!(
            ctx.available(),
            before,
            "cancelled accept must immediately refund its charge"
        );

        // Now deliver a Tier 0 offer and accept it with sync_provider to prove acceptor unparked.
        let token = *b"after-cancel-t0!";
        peer.write_all(&tier0_offer(1, 601, token))?;
        let sync = sync_provider();
        let sync_grants = grants_for(&sync, &binding, &net);
        let sync_cfg = make_config(1 << 20, &sync, &sync_grants, &launch);
        ctx.run = &raw const sync_cfg;
        let mut ok_out = empty_buf();
        let accepted =
            unsafe { hirsel_core_place_link_accept(&raw mut ctx, entry, ROOM, &raw mut ok_out, 0) };
        assert_eq!(
            (accepted.status, accepted.error, accepted.value),
            (0, IoError::OK, 0)
        );
        let ord = u64::from_le_bytes(buf_bytes(&ok_out)[..8].try_into().unwrap());
        assert_eq!(
            unsafe { hirsel_core_place_link_close(&raw mut ctx, ord, 3, 0) }.value,
            0
        );
        assert_eq!(binding.places[0].service.pump_count(), 0);
    }

    // 2. Reply-install capacity refusal on Tier 0 `open` and `accept`:
    //    payer has room for `2*room + SLOT_OVERHEAD` (+16 B), NOT for the 57/59-byte reply.
    //    Must refund `2*room + SLOT_OVERHEAD`, free the slot, and close/withdraw the Tier 0 link.
    {
        let sync = sync_provider();
        let (open_binding, mut open_peer) = start_binding()?;
        let (acc_binding, mut acc_peer) = start_binding()?;
        let open_grants = grants_for(&sync, &open_binding, &net);
        let acc_grants = grants_for(&sync, &acc_binding, &net);

        let tight_limit = paid + 16;
        let open_cfg = make_config(tight_limit, &sync, &open_grants, &launch);
        let acc_cfg = make_config(tight_limit, &sync, &acc_grants, &launch);
        let mut open_ctx = hirsel_rt_kernel::context::new(tight_limit);
        open_ctx.run = &raw const open_cfg;
        let execution = Execution::contained();
        let _scope = unsafe { ExecutionScope::enter(&execution) };
        let mut acc_ctx = hirsel_rt_kernel::context::new(tight_limit);
        acc_ctx.run = &raw const acc_cfg;
        let entry = unsafe { super::wire_check::link_entry(&execution, &acc_ctx) }?;

        let tok_open_fail = *b"open-reply-oom!!";
        let tok_acc_fail = *b"acc-reply-oom!!!";
        let server = std::thread::spawn(move || -> std::io::Result<()> {
            let (op, id) = read_exchange(&mut open_peer)?;
            assert_eq!(op, exchange::LINK);
            open_peer.write_all(&encode_exchange(
                id,
                Message::Answer(&tier0_open_reply(701, tok_open_fail)),
            ))?;
            acc_peer.write_all(&tier0_offer(1, 702, tok_acc_fail))?;
            Ok(())
        });

        // 2a. Open hits install_reply capacity failure -> must refund + withdraw token.
        let open_before = open_ctx.available();
        let (p, b) = (view(&same_pack), view(WS_BASE));
        let mut out = empty_buf();
        let failed_open = unsafe {
            hirsel_core_place_link_open(
                &raw mut open_ctx,
                1,
                2,
                &raw const p,
                &raw const b,
                ROOM,
                &raw mut out,
                0,
            )
        };
        assert_eq!(failed_open.error, IoError { tag: 1, code: 0 });
        assert_eq!(out.len, 0);
        assert_eq!(
            open_ctx.available(),
            open_before,
            "open reply-install capacity refusal must refund 2*room + SLOT_OVERHEAD"
        );
        assert_eq!(
            open_binding.places[0].service.link_count(),
            0,
            "open reply-install capacity refusal must not leak a link slot"
        );
        let late_holder = carrier::meet(tok_open_fail, false, carrier::Room::unpaid(ROOM));
        assert!(matches!(
            late_holder.inbound.take(|| super::link::Waiter {
                completion: super::Completion::new(),
                token: 0,
            }),
            carrier::Taken::Closed
        ));

        // 2b. Opener meets `tok_acc_fail`; holder hits install_reply capacity failure on accept ->
        //     must refund holder's charge, free holder's slot, and close opener's queues with Gone.
        let opener_waiting = carrier::meet(tok_acc_fail, true, carrier::Room::unpaid(ROOM));
        let acc_before = acc_ctx.available();
        let mut acc_out = empty_buf();
        let failed_acc = unsafe {
            hirsel_core_place_link_accept(&raw mut acc_ctx, entry, ROOM, &raw mut acc_out, 0)
        };
        assert_eq!(failed_acc.error, IoError { tag: 1, code: 0 });
        assert_eq!(acc_out.len, 0);
        assert_eq!(
            acc_ctx.available(),
            acc_before,
            "accept reply-install capacity refusal must refund 2*room + SLOT_OVERHEAD"
        );
        assert_eq!(
            acc_binding.places[0].service.link_count(),
            0,
            "accept reply-install capacity refusal must not leak a link slot"
        );
        assert!(matches!(
            opener_waiting.inbound.take(|| super::link::Waiter {
                completion: super::Completion::new(),
                token: 0,
            }),
            carrier::Taken::Closed
        ));
        assert_eq!(
            opener_waiting.outbound.push(b"after-acc-oom".to_vec()),
            Err(3)
        );

        #[expect(
            clippy::disallowed_methods,
            reason = "unit check joins its peer thread"
        )]
        server
            .join()
            .map_err(|_| std::io::Error::other("peer thread panicked"))??;
    }

    // 3. Abandoned Tier 0 token met after abandonment refunds paid charge immediately.
    {
        let ctx = hirsel_rt_kernel::context::new(1 << 20);
        let before = ctx.available();
        let token = *b"abandoned-paid!!";
        carrier::abandon(token);
        let payer = unsafe { ctx.current.payer() };
        payer.admit(Some(paid)).unwrap();
        let cell = hirsel_rt_kernel::funding::charge::ChargeCell::new(
            hirsel_rt_kernel::funding::charge::Charge::new(payer, paid),
        );
        let weak = std::sync::Arc::downgrade(&cell);
        let end = carrier::meet(
            token,
            true,
            carrier::Room {
                bytes: ROOM,
                paid: Some(cell),
            },
        );
        assert!(
            weak.upgrade().is_none(),
            "abandoned Tier 0 meet must drop paid charge immediately"
        );
        assert_eq!(ctx.available(), before);
        drop(end);
    }

    Ok(())
}
