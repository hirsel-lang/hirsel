//! Pointer modes (§2.1) and the affine ownership state (§2.4).
//!
//! Every pointer to a block (a node, a carrier's storage or a region) has the mode its
//! defining instruction gives it: `Owned` (an `alloc`, a region's `open`, a `share`
//! result, a `take` read of a holder word, an `own` parameter or call result), `Null`
//! (the constant 0), or `Other` (borrowed or immortal). A block parameter's mode is
//! the join of its arguments': `Owned` with `Null` is `Owned`; `Owned` with `Other` is
//! refused (`ModeJoin`). A pointer to a place, a static, code or a runtime token other
//! than a region names no block, so it owns none: its place's own state says what it
//! holds.
//!
//! Each `Owned` value gets one state bit: whether it may be consumed. A store into a
//! holder word, a `free`, `release` or region `close`, an `own` argument or result,
//! an install into an owning carrier (a `carrier .. block` into a `seq`, `columns`
//! or `map` reached through no `View` field), and a block-edge argument consume it.
//! An install into a view carrier consumes nothing: the carrier's data word borrows
//! the block (`stale`). Any other use of a consumed value is
//! `UseAfterConsume`, a second consume `DoubleConsume`. A holder word stored, or an
//! `own` slot filled, from a value that owns nothing is `ForgedOwner`. Leaks are
//! allowed: nothing requires an `Owned` value to be consumed before an exit.
//!
//! A borrow a callee stores into a place its caller lent it as `mut` outlives the
//! call: it must be rooted at a parameter that place's anchor keeps (§3.8), or
//! `BorrowEscape`.

use super::*;
use crate::wf::places::{At, CarrierAccess, Walked, unwrap_view};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::wf) enum Mode {
    /// Not a pointer to a block.
    Plain,
    /// A borrowed or immortal pointer to a block: owns nothing.
    Other,
    /// The null pointer constant.
    Null,
    /// The one ownership capability of a block (or of one holder count).
    Owned,
}

pub(in crate::wf) struct Modes {
    pub(in crate::wf) mode: Vec<Mode>,
    /// Per value: its consumed bit, an index from `0` (`u32::MAX` if not `Owned`).
    pub(in crate::wf) bit: Vec<u32>,
    pub(in crate::wf) owned: usize,
    /// Per address: the pointer value its walk starts from.
    pub(in crate::wf) base: Vec<Option<ValueId>>,
    /// Per address: whether its place is a holder word (`box`, inline resource or
    /// region, or a counted holder).
    pub(in crate::wf) holder: Vec<bool>,
    /// Whether some instruction or return gives up a pointer to a block, which then
    /// must be an owner.
    pub(in crate::wf) gives_up: bool,
    /// Per address, when the body moves bytes: whether its place owns something (a
    /// holder word or a row with a drop recipe). A `move` of bytes that own nothing
    /// leaves nothing behind to drop; it is a plain copy.
    pub(in crate::wf) owning: Vec<bool>,
    pub(in crate::wf) buffers: Vec<bool>,
    /// Per address a `carrier .. block` fills: whether the carrier owns its storage,
    /// reached through no `View` field or locator.
    pub(in crate::wf) owns_storage: Vec<bool>,
    /// For an install into a region buffer, the token the carrier carries on.
    pub(in crate::wf) region_installs: HashMap<(AddressId, ValueId), ValueId>,
}

impl Modes {
    pub(in crate::wf) fn owned(&self, v: ValueId) -> bool {
        self.mode[v.index()] == Mode::Owned
    }
    /// Whether installing `block` into the carrier at `to` gives the block up to it.
    pub(in crate::wf) fn installs(&self, to: AddressId, block: ValueId) -> bool {
        self.owned(block) && self.owns_storage.get(to.index()).copied().unwrap_or(false)
    }
}

/// The modes of `b`'s values, refusing a block parameter that joins an owned
/// pointer with one that owns nothing.
pub(in crate::wf) fn modes(
    m: &Module,
    sig: &Signature,
    b: &Body,
    ats: &[Walked],
    layouts: &mut crate::wf::own_names::Layouts<'_, '_>,
    scratch: &Debit<'_>,
) -> Result<Modes, Error> {
    let mut mode = Vec::new();
    scratch.reserve(&mut mode, b.values.len())?;
    let ptr = |v: ValueId| match b.values[v.index()] {
        Ty::Ptr(pt) => matches!(
            m.pointees.get(pt.index()),
            Some(
                Pointee::Node(_)
                    | Pointee::Storage(_)
                    | Pointee::Writer(_)
                    | Pointee::Token(TokenKind::Region)
            )
        ),
        _ => false,
    };
    mode.extend((0..b.values.len()).map(|v| {
        if ptr(ValueId(v as u32)) {
            Mode::Other
        } else {
            Mode::Plain
        }
    }));
    let mut holder = Vec::new();
    scratch.reserve(&mut holder, b.addresses.len())?;
    holder.extend(
        ats.iter()
            .map(|w| matches!(w.at, At::Pointer(_) | At::Counted(_))),
    );
    let mut base: Vec<Option<ValueId>> = Vec::new();
    scratch.reserve(&mut base, b.addresses.len())?;
    for a in &b.addresses {
        let v = match a.base {
            AddressBase::Value(v) => Some(v),
            AddressBase::Address(x) => base[x.index()],
            AddressBase::Slot(_) => None,
        };
        base.push(v);
    }
    let entry = b
        .blocks
        .first()
        .and_then(|k| k.params.get(&b.pools.values))
        .unwrap_or_default();
    let skip = usize::from(sig.dest.is_some());
    for (k, p) in sig.params.iter().enumerate() {
        if let (Param::Own(_), Some(&v)) = (p, entry.get(k + skip))
            && ptr(v)
        {
            mode[v.index()] = Mode::Owned;
        }
    }
    for i in &b.insts {
        match *i {
            Inst::Alloc { result, .. }
            | Inst::RegionOpen { result }
            | Inst::Share { to: result, .. }
                if ptr(result) =>
            {
                mode[result.index()] = Mode::Owned
            }
            Inst::Const { result, bits: 0 } if ptr(result) => mode[result.index()] = Mode::Null,
            // A take of a holder word, or of a carrier's data word, takes the one
            // owner of its block; the read's drop leaves the place without it.
            Inst::Read {
                result,
                address,
                mode: ReadMode::Take,
            } if ptr(result) && (holder[address.index()] || data_word(b, address)) => {
                let w = &ats[address.index()];
                refuse(
                    !(data_word(b, address) && (w.view || w.buffer)),
                    Kind::ForgedOwner,
                    || {
                        format!(
                            "a{}: taking borrowed or region storage as an owner",
                            address.0
                        )
                    },
                )
                .map_err(Error::Own)?;
                mode[result.index()] = Mode::Owned
            }
            Inst::Call { call } => {
                let site = &b.calls[call.index()];
                let csig = &m.signatures[site.signature.index()];
                let results = site.results.get(&b.pools.values).unwrap_or_default();
                for (v, r) in results.iter().zip(&csig.results) {
                    if matches!(r, Result_::Own(_)) && ptr(*v) {
                        mode[v.index()] = Mode::Owned;
                    }
                }
            }
            _ => {}
        }
    }
    // A block parameter takes the join of its arguments: `None` until one reaches it.
    let mut param: Vec<Option<Mode>> = Vec::new();
    scratch.reserve(&mut param, b.values.len())?;
    param.resize(b.values.len(), None);
    let mut joined = Vec::new();
    scratch.reserve(&mut joined, b.values.len())?;
    joined.resize(b.values.len(), false);
    for k in b.blocks.iter().skip(1) {
        for v in k.params.get(&b.pools.values).unwrap_or_default() {
            joined[v.index()] = true;
        }
    }
    let at = |param: &[Option<Mode>], v: ValueId| {
        if joined[v.index()] {
            param[v.index()]
        } else {
            Some(mode[v.index()])
        }
    };
    loop {
        scratch.check()?;
        let mut grew = false;
        for e in &b.edges {
            for (a, p) in ptr_args(b, e).into_iter().filter(|&(_, p)| ptr(p)) {
                let Some(x) = at(&param, a) else { continue };
                let old = param[p.index()];
                let next = match (old, x) {
                    (None, x) => x,
                    (Some(y), x) if y == x => y,
                    (Some(Mode::Null), x) | (Some(x), Mode::Null) => x,
                    (Some(_), _) => {
                        refuse(false, Kind::ModeJoin, || {
                            format!(
                                "v{}: joins an owned pointer with one that owns nothing",
                                p.0
                            )
                        })
                        .map_err(|r| Error::Own(r.in_block(e.target.index())))?;
                        Mode::Owned
                    }
                };
                if old != Some(next) {
                    param[p.index()] = Some(next);
                    grew = true;
                }
            }
        }
        if !grew {
            break;
        }
    }
    for (v, p) in param.iter().enumerate() {
        if let Some(p) = p {
            mode[v] = *p;
        }
    }
    let mut bit = Vec::new();
    scratch.reserve(&mut bit, b.values.len())?;
    let mut owned = 0;
    for x in &mode {
        bit.push(if *x == Mode::Owned {
            owned += 1;
            owned as u32 - 1
        } else {
            u32::MAX
        });
    }
    let own_param = |site: &CallSite, k: usize| {
        let csig = &m.signatures[site.signature.index()];
        let skip = usize::from(matches!(site.callee, Callee::Closure(_)));
        k.checked_sub(usize::from(csig.dest.is_some()))
            .and_then(|k| csig.params.get(k + skip))
            .is_some_and(|p| matches!(p, Param::Own(_)))
    };
    let mut region_installs = HashMap::new();
    let mut allocations = HashMap::new();
    for inst in &b.insts {
        if let Inst::Alloc {
            result,
            place: AllocPlace::Region(token),
            ..
        } = *inst
        {
            scratch.allocation::<(ValueId, ValueId)>(1)?;
            allocations.insert(result, token);
        }
    }
    let mut owns_storage = Vec::new();
    scratch.reserve(&mut owns_storage, b.addresses.len())?;
    owns_storage.resize(b.addresses.len(), false);
    for i in &b.insts {
        if let Inst::Carrier {
            to,
            kind: CarrierKind::Block { block, .. },
        } = *i
            && let Some(w) = ats.get(to.index())
        {
            if w.carrier(m) == Some(CarrierAccess::Buffer) {
                let r = allocations.get(&block).copied();
                refuse(
                    mode[block.index()] == Mode::Owned && r.is_some(),
                    Kind::ForgedOwner,
                    || format!("a{}: a buffer requires an owned region allocation", to.0),
                )
                .map_err(Error::Own)?;
                scratch.allocation::<((AddressId, ValueId), ValueId)>(1)?;
                region_installs.insert((to, block), r.expect("checked region allocation"));
            }
            owns_storage[to.index()] = !w.view && !unwrap_view(m, w.at.clone()).1;
        }
    }
    let gives_up = b.insts.iter().any(|i| match *i {
        Inst::Free { .. } | Inst::RegionClose { .. } | Inst::Release { .. } => true,
        Inst::Carrier {
            to,
            kind: CarrierKind::Block { block, .. },
        } => mode[block.index()] == Mode::Owned && owns_storage[to.index()],
        Inst::Store { address, value } => store_takes(b, &holder, &mode, address, value),
        Inst::Call { call } => {
            let site = &b.calls[call.index()];
            let args = site.args.get(&b.pools.args).unwrap_or_default();
            args.iter()
                .enumerate()
                .any(|(k, a)| matches!(*a, Arg::Value(v) if ptr(v) && own_param(site, k)))
        }
        _ => false,
    }) || b.terminators.iter().any(|t| {
        matches!(t, Terminator::Return(r) if r
            .get(&b.pools.values)
            .unwrap_or_default()
            .iter()
            .zip(&sig.results)
            .any(|(&v, r)| ptr(v) && matches!(r, Result_::Own(_))))
    });
    let mut buffers = Vec::new();
    if b.insts.iter().any(|i| {
        matches!(
            i,
            Inst::Copy { .. } | Inst::Drop { .. } | Inst::Carrier { .. }
        )
    }) {
        let rows = layouts.rows()?;
        scratch.reserve(&mut buffers, b.addresses.len())?;
        buffers.extend(ats.iter().map(|w| {
            w.carrier(m) == Some(CarrierAccess::Buffer)
                || matches!(w.at, At::Declared(t) if rows[t.index()].has_buffer)
        }));
    }
    let mut owning = Vec::new();
    let moves = b.insts.iter().any(|i| {
        matches!(
            i,
            Inst::Copy {
                transfer: Transfer::Move,
                ..
            }
        )
    });
    if moves {
        let rows = layouts.rows()?;
        scratch.reserve(&mut owning, b.addresses.len())?;
        owning.extend(b.addresses.iter().zip(&holder).map(|(a, &h)| {
            h || matches!(a.ty, PlaceTy::Declared(t) if rows.get(t.index()).is_some_and(|r| !r.plain))
        }));
    }
    Ok(Modes {
        mode,
        bit,
        owned,
        base,
        holder,
        gives_up,
        owning,
        buffers,
        owns_storage,
        region_installs,
    })
}

/// Whether `a` is a carrier's `seq data` word, the owner of its storage block.
/// Whether storing `value` at `address` gives its owner up to that place: a holder
/// word takes only an owner; a carrier's data word and a whole pointer slot (§3.3)
/// take an owned value. Any other pointer word holds a borrow (§3.4): the owner
/// keeps it.
fn store_takes(
    b: &Body,
    holder: &[bool],
    mode: &[Mode],
    address: AddressId,
    value: ValueId,
) -> bool {
    if !matches!(b.values[value.index()], Ty::Ptr(_)) {
        return false;
    }
    if holder[address.index()] {
        return true;
    }
    let a = &b.addresses[address.index()];
    mode[value.index()] == Mode::Owned
        && (data_word(b, address)
            || matches!(a.base, AddressBase::Slot(_))
                && a.steps.get(&b.pools.steps).is_none_or(|s| s.is_empty()))
}

impl Modes {
    /// [`store_takes`] for this body's modes.
    pub(in crate::wf) fn store_takes(&self, b: &Body, address: AddressId, value: ValueId) -> bool {
        store_takes(b, &self.holder, &self.mode, address, value)
    }
}

fn data_word(b: &Body, a: AddressId) -> bool {
    b.addresses[a.index()]
        .steps
        .get(&b.pools.steps)
        .and_then(|s| s.last())
        .is_some_and(|s| matches!(s, Step::Seq(SeqWord::Data)))
}

/// What a callee may keep (§3.8): a pointer that owns nothing, stored into the
/// place its caller lent it as `dest` or as a `mut` parameter, is rooted at
/// parameters that place's anchor keeps. One rooted at a local slot never is. A
/// pointer to a static, code or a descriptor is immortal and may be kept anywhere.
/// A projected call's result borrows its anchor arguments' places (OWN-20), so
/// its root stands for theirs.
pub(in crate::wf) fn keeps(
    m: &Module,
    sig: &Signature,
    b: &Body,
    n: &Names,
    modes: &Modes,
    entry: usize,
    scratch: &Debit<'_>,
) -> Result<(), Error> {
    let slots = b.slots.len();
    let mut projected = Vec::new();
    for i in &b.insts {
        if let Inst::Call { call } = *i {
            let s = &m.signatures[b.calls[call.index()].signature.index()];
            if s.dest.is_none() && s.result_anchors().next().is_some() {
                scratch.reserve(&mut projected, 1)?;
                projected.push(call.index());
            }
        }
    }
    // The roots a value borrows from: its places' roots, a projected result's
    // through its call's anchor arguments.
    let origins = |v: ValueId| -> Result<Vec<usize>, Error> {
        let (mut out, mut seen) = (Vec::new(), Vec::new());
        let mut work = Vec::new();
        scratch.reserve(&mut work, n.vals[v.index()].len())?;
        work.extend(n.vals[v.index()].iter().map(|q| q.root));
        while let Some(r) = work.pop() {
            if seen.contains(&r) {
                continue;
            }
            scratch.reserve(&mut seen, 1)?;
            seen.push(r);
            let Some(&call) = r.checked_sub(slots + entry).and_then(|k| projected.get(k)) else {
                scratch.reserve(&mut out, 1)?;
                out.push(r);
                continue;
            };
            let site = &b.calls[call];
            let csig = &m.signatures[site.signature.index()];
            let args = site.args.get(&b.pools.args).unwrap_or_default();
            let skip = usize::from(matches!(site.callee, Callee::Closure(_)));
            for k in csig.result_anchors() {
                let at = (k as usize).checked_sub(skip).and_then(|i| args.get(i));
                if let Some(Arg::Address(a)) = at {
                    let from = n.addrs[a.index()].iter().chain(&n.derefs[a.index()]);
                    scratch.reserve(&mut work, from.clone().count())?;
                    work.extend(from.map(|p| p.root));
                }
            }
        }
        Ok(out)
    };
    let skip = usize::from(sig.dest.is_some());
    // The entry parameter a place is rooted at: `Held::Result` for the dest.
    let held = |root: usize| -> Option<Held> {
        let e = root.checked_sub(slots).filter(|&e| e < entry)?;
        match e.checked_sub(skip) {
            None => Some(Held::Result),
            Some(k) => Some(Held::Param(k as u32)),
        }
    };
    for (bi, block) in b.blocks.iter().enumerate() {
        for i in block.insts.get(&b.insts).unwrap_or_default() {
            let Inst::Store { address, value } = *i else {
                continue;
            };
            let Ty::Ptr(pt) = b.values[value.index()] else {
                continue;
            };
            if matches!(modes.mode[value.index()], Mode::Owned | Mode::Null)
                || matches!(
                    m.pointees.get(pt.index()),
                    Some(
                        Pointee::Static(_)
                            | Pointee::Function(_)
                            | Pointee::Descriptor(_)
                            | Pointee::Pack(_)
                            | Pointee::PackSlot(_)
                            | Pointee::PackEntry(_)
                    )
                )
            {
                continue;
            }
            for into in n.addrs[address.index()].iter().filter_map(|p| held(p.root)) {
                let lent = match into {
                    Held::Input(_) => unreachable!("a store target is an output"),
                    Held::Result => true,
                    Held::Param(k) => matches!(
                        sig.params.get(k as usize),
                        Some(
                            Param::Address {
                                loan: Loan::Mut,
                                ..
                            } | Param::Borrow {
                                loan: Loan::Mut,
                                ..
                            }
                        )
                    ),
                };
                if !lent {
                    continue;
                }
                for root in origins(value)? {
                    let kept = held(root).is_some_and(|from| match from {
                        Held::Param(j) => sig.anchors.contains(&Kept {
                            fields: vec![],
                            into,
                            from: if matches!(
                                m.pointees[pt.index()],
                                Pointee::Token(TokenKind::Region)
                            ) {
                                KeptFrom::Region(j)
                            } else {
                                KeptFrom::Place(j)
                            },
                        }),
                        Held::Input(_) | Held::Result => false,
                    });
                    refuse(kept, Kind::BorrowEscape, || {
                        format!(
                            "v{}: a borrow of {} kept in a place the caller lent, without an anchor",
                            value.0,
                            if root < slots { "a local slot" } else { "a parameter" }
                        )
                    })
                    .map_err(|r| Error::Own(r.in_block(bi)))?;
                }
            }
        }
    }
    Ok(())
}
