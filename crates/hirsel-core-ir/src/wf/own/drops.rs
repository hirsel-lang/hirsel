//! The places a body's drops may reach (`take` reads and `move` copies leave
//! their source as a drop does), and the carrier slices that would write into one.

use super::super::own_names::{Layouts, Names, Pl, overlap};
use super::super::*;
use crate::decode::Debit;
use RefusalKind as Kind;

/// The places some drop may reach, and whether one reaches a view parameter's
/// place. A carrier slice into a dropping place that a drop reaches is refused.
pub(super) fn tracked(
    b: &Body,
    n: &Names,
    j: &Names,
    views: &[bool],
    layouts: &mut Layouts<'_, '_>,
    scratch: &Debit<'_>,
) -> Result<(Vec<Pl>, bool), Error> {
    let mut tracked: Vec<Pl> = Vec::new();
    let mut any_view_drop = false;
    for i in &b.insts {
        // A `take` read and a `move` copy leave their source as a drop does.
        if let Inst::Drop { address, .. }
        | Inst::Read {
            address,
            mode: ReadMode::Take,
            ..
        }
        | Inst::Copy {
            from: address,
            transfer: Transfer::Move,
            ..
        } = *i
        {
            for r in &n.addrs[address.index()] {
                any_view_drop |= r.root >= b.slots.len() && views[r.root - b.slots.len()];
            }
            for r in n.addrs[address.index()]
                .iter()
                .chain(&j.addrs[address.index()])
            {
                if !r.cut && !tracked.contains(r) {
                    scratch.reserve(&mut tracked, 1)?;
                    tracked.push(r.clone());
                }
            }
        }
    }
    for i in &b.insts {
        if let Inst::Carrier {
            to,
            kind: CarrierKind::Slice { .. },
        } = *i
        {
            let target_drops = match b.addresses[to.index()].ty {
                PlaceTy::Declared(t) => layouts.rows()?.get(t.index()).is_some_and(|r| r.drops),
                PlaceTy::Value(_) => false,
            };
            if target_drops {
                let is_dropped = n.addrs[to.index()]
                    .iter()
                    .chain(&j.addrs[to.index()])
                    .any(|p| tracked.iter().any(|t| overlap(p, t)));
                refuse(!is_dropped, Kind::SliceIntoDropping, || {
                    format!("a{}: carrier slice targets a dropping place", to.0)
                })
                .map_err(Error::Own)?;
            }
        }
    }
    Ok((tracked, any_view_drop))
}

/// The calls whose signature marks their dest a view (OWN-20), with that dest:
/// its places borrow the anchor arguments' places, so they are tracked.
pub(super) fn borrows(
    m: &Module,
    b: &Body,
    n: &Names,
    j: &Names,
    tracked: &mut Vec<Pl>,
    scratch: &Debit<'_>,
) -> Result<Vec<(usize, Arg)>, Error> {
    let mut borrows = Vec::new();
    for i in &b.insts {
        let Inst::Call { call } = *i else { continue };
        let site = &b.calls[call.index()];
        let csig = &m.signatures[site.signature.index()];
        let args = site.args.get(&b.pools.args).unwrap_or_default();
        if csig.result_anchors().next().is_none() {
            continue;
        }
        let dest = if csig.dest.is_some() {
            args[0]
        } else {
            Arg::Value(site.results.get(&b.pools.values).unwrap()[0])
        };
        for p in n.places(dest).iter().chain(j.places(dest)) {
            if !tracked.contains(p) {
                scratch.reserve(tracked, 1)?;
                scratch.allocation::<(u8, u32, u32)>(p.steps.len())?;
                tracked.push(p.clone());
            }
        }
        scratch.reserve(&mut borrows, 1)?;
        borrows.push((call.index(), dest));
    }
    Ok(borrows)
}
