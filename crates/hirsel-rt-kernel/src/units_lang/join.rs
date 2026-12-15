//! Joining and consuming ended helper Units (`join`, `try_join`, `consume`).
use super::*;

/// Consume an ended helper. A join delivers the result or the cause chain.
/// The spawn's charge is released except what the delivered owners keep.
/// Refunds the helper posted before its end are folded here, so the joiner's
/// next admission sees them.
#[expect(clippy::unreachable, reason = "join runs before end take")]
pub(super) unsafe fn consume(
    context: *mut Context,
    h: *mut HelperH,
    dest: Option<*mut u8>,
) -> (bool, Causes) {
    // SAFETY: the owner consumes the sole handle once.
    unsafe {
        let u = unit();
        u.ctx.wait_sub();
        let key = h.expose_provenance();
        let HelperH {
            state,
            charge: mut held,
            ..
        } = *Box::from_raw(h);
        cores::refund_loan(u, key);
        let JoinState::Ended(outcome) = state else {
            unreachable!("join before end take")
        };
        let JoinOutcome {
            ended,
            terms,
            value,
            ..
        } = *outcome;
        if let Some((donor, _)) = terms.resources.and_then(|r| r.donor) {
            crate::steps::settle(donor, ended.residual);
        }
        let mut chain = Causes::default();
        if !ended.failed {
            let v = &value;
            if let Some(dest) = dest
                && !dest.is_null()
            {
                let s = live_charge(v.item().as_ptr(), &terms.layout.owners);
                let payer = held.partition(s);
                unpack(
                    context,
                    payer,
                    v.item(),
                    v.item_sockets(),
                    dest,
                    terms.layout.bytes,
                    &terms.layout.owners,
                );
            } else {
                drop_packed_owners(
                    context,
                    u,
                    v.item().as_ptr(),
                    &terms.layout.owners,
                    v.item_sockets(),
                );
            }
        } else if dest.is_some() {
            for cause in ended.causes {
                let cell = Cell::prepaid(held.partition(charge::CAUSE_CELL));
                cause.unpack_into(&*context, &mut held, cell.as_ptr());
                chain.append(cell);
            }
        }
        u.ctx.drop_value(value);
        drop(held);
        (*context).current.drain();
        (ended.failed, chain)
    }
}

/// `join` on a helper's handle; `REC` and `resumed` as `wait_end`'s.
#[inline(always)]
pub(crate) unsafe fn join<const REC: bool>(
    context: *mut Context,
    task: *mut tasks::TaskHandle,
    result: *mut u8,
    site: u64,
    resumed: bool,
) -> Option<tasks::Join> {
    let h = helper_of(task);
    // SAFETY: as `hirsel_core_join`.
    unsafe {
        #[cfg(feature = "sim-world")]
        if !resumed && crate::sim_hooks::is_active() {
            let child_id = helper_sim_id(h);
            crate::sim_hooks::on_crossing(crate::sim_hooks::CrossingPoint::before(
                crate::sim_hooks::CrossingKind::UnitJoin(child_id),
                None,
            ));
        }
        if !wait_end::<REC>(context, h, site, false, resumed)? {
            return Some(tasks::Join {
                kind: 0,
                causes: ptr::null_mut(),
                status: 1,
            });
        }
        let (failed, chain) = consume(context, h, Some(result));
        let cancelled = chain.iter().next().is_some_and(|c| c.kind() == CANCELLED);
        Some(tasks::Join {
            kind: if cancelled { 2 } else { u8::from(failed) },
            causes: chain.into_raw(),
            status: 0,
        })
    }
}

/// `task.try_join` on a helper's handle: take what has reached the unit, then
/// join an ended helper as `join` does, or record a JOIN poll and keep the handle.
/// # Safety
/// As `hirsel_core_try_join`.
pub(crate) unsafe fn try_join(
    context: *mut Context,
    task: *mut tasks::TaskHandle,
    result: *mut u8,
) -> tasks::TryJoin {
    let h = helper_of(task);
    // SAFETY: as `hirsel_core_try_join`; the owner pins the handle.
    unsafe {
        #[cfg(feature = "sim-world")]
        if crate::sim_hooks::is_active() {
            let child_id = helper_sim_id(h);
            crate::sim_hooks::on_crossing(crate::sim_hooks::CrossingPoint::before(
                crate::sim_hooks::CrossingKind::UnitTryJoin(child_id),
                None,
            ));
        }
        let u = unit();
        if matches!((*h).state, JoinState::Running(_)) {
            u.reach();
            pump(u);
        }
        if !matches!((*h).state, JoinState::Ended(_)) {
            return tasks::TryJoin::running(0);
        }
        let (failed, chain) = consume(context, h, Some(result));
        let cancelled = chain.iter().next().is_some_and(|c| c.kind() == CANCELLED);
        tasks::TryJoin {
            kind: if cancelled { 2 } else { u8::from(failed) },
            causes: chain.into_raw(),
        }
    }
}
