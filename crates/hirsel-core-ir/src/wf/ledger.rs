//! The element ledger of owning carriers (§2.7, §3.5): a carrier's length words move
//! only through the closed length instructions under their proven preconditions
//! (`LenWord`), and an element left without a value is written again before anything
//! else can see the carrier (`ElementHole`).
//!
//! A hole never lives across a block edge, so each block is checked alone, from
//! `Sealed`: no fixed point is needed. `facts` supplies which addresses lie in an
//! owning carrier's elements or are its words, and which length preconditions it
//! could not prove ([`super::facts::Ledger`]).

use super::facts::Ledger;
use super::own_names::Pl;
use super::{Error, Refusal, RefusalKind as Kind, refuse};
use crate::decode::Debit;
use crate::*;

/// What an instruction does to the ledger of the carriers it touches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::wf) enum Event {
    /// A drop, take or move out of the element place: it is dead until written.
    Open(Pl),
    /// A whole write of the element place: it covers a hole at or under it.
    Close(Pl),
    /// A walk to the element place: it must not pass through a dead one.
    Walk(Pl),
    /// A read or partial write of an element: no element may be dead.
    Elem,
    /// An instruction that may run code, leave the block, or change a carrier's
    /// length or storage: no element may be dead.
    Seal,
    /// A ranged move out of elements: it leaves a run of holes no write covers.
    Strand,
    /// A length precondition: `true` when proven, `false` for a raw write of an
    /// owning carrier's word or an unproven closed instruction.
    Guard(bool),
}

/// Whether the write of `w` covers the hole `h`: `h` lies at or under `w`.
pub(in crate::wf) fn covers(w: &Pl, h: &Pl) -> bool {
    !w.cut && !h.cut && w.root == h.root && h.steps.starts_with(&w.steps)
}

/// The places `inst` reaches. Any other instruction that names a place seals the
/// ledger, which no hole survives.
fn addresses(inst: &Inst) -> impl Iterator<Item = AddressId> {
    let (a, b) = match *inst {
        Inst::Address { address, .. }
        | Inst::Pointer { address, .. }
        | Inst::Read { address, .. }
        | Inst::Store { address, .. }
        | Inst::Case { address, .. }
        | Inst::SetCase { address, .. }
        | Inst::Drop { address, .. } => (Some(address), None),
        Inst::PutLanes { to, .. } => (Some(to), None),
        Inst::Copy { to, from, .. } | Inst::Move { to, from, .. } => (Some(to), Some(from)),
        _ => (None, None),
    };
    a.into_iter().chain(b)
}

/// The ledger events of instruction `gi` (an index into `Body::insts`), in order.
pub(in crate::wf) fn events(b: &Body, l: &Ledger, gi: usize, inst: &Inst, out: &mut Vec<Event>) {
    out.clear();
    let elem = |a: AddressId| l.elem.get(a.index()).and_then(Option::as_ref);
    let word = |a: AddressId| l.word.get(a.index()).copied().unwrap_or(false);
    let access = |a: AddressId, out: &mut Vec<Event>| {
        if elem(a).is_some() {
            out.push(Event::Elem);
        }
    };
    // A place under an element's pointer is reached through that element: any use of
    // it walks there.
    for a in addresses(inst) {
        if let Some(k) = l.under.get(a.index()).and_then(Option::as_ref) {
            out.push(Event::Walk(k.clone()));
        }
    }
    match *inst {
        Inst::Address { address, .. } | Inst::Pointer { address, .. } => {
            if let Some(k) = elem(address) {
                out.push(Event::Walk(k.clone()));
            }
        }
        Inst::Read { address, mode, .. } => match (elem(address), mode) {
            (Some(k), ReadMode::Take) => out.push(Event::Open(k.clone())),
            (Some(_), _) => out.push(Event::Elem),
            (None, _) => {}
        },
        Inst::Case { address, .. } | Inst::SetCase { address, .. } => access(address, out),
        Inst::PutLanes { to, .. } => access(to, out),
        Inst::Store { address, .. } => {
            if let Some(k) = elem(address) {
                out.push(Event::Close(k.clone()));
            }
            if word(address) {
                out.extend([Event::Seal, Event::Guard(false)]);
            }
        }
        Inst::Copy {
            to,
            from,
            len,
            transfer,
        } => {
            let whole = len == CopyLen::Whole;
            match (elem(from), transfer, whole) {
                (Some(k), Transfer::Move, true) => out.push(Event::Open(k.clone())),
                // A ranged move `facts` proves empty moves nothing out.
                (Some(_), Transfer::Move, false) if !l.unproven.contains(&gi) => {}
                (Some(_), Transfer::Move, false) => out.push(Event::Strand),
                (Some(_), _, _) => out.push(Event::Elem),
                (None, ..) => {}
            }
            match elem(to) {
                Some(k) if whole => out.push(Event::Close(k.clone())),
                Some(_) => out.push(Event::Elem),
                None => {}
            }
            if word(to) {
                out.extend([Event::Seal, Event::Guard(false)]);
            }
        }
        Inst::Move { to, from, .. } => {
            access(from, out);
            access(to, out);
            if word(to) {
                out.extend([Event::Seal, Event::Guard(false)]);
            }
        }
        Inst::Drop { address, .. } => match elem(address) {
            Some(k) => out.push(Event::Open(k.clone())),
            // Another place's drop may run a finalizer.
            None => out.push(Event::Seal),
        },
        Inst::Const { .. }
        | Inst::ReadStatic { .. }
        | Inst::FunctionRef { .. }
        | Inst::DescriptorRef { .. }
        | Inst::Unary { .. }
        | Inst::Binary { .. }
        | Inst::Compare { .. }
        | Inst::Convert { .. }
        | Inst::IntArith { .. }
        | Inst::MulAdd { .. }
        | Inst::ScalarUnary { .. }
        | Inst::StorageLive { .. }
        | Inst::StorageDead { .. }
        | Inst::LayoutConst { .. }
        | Inst::CompactWidth { .. }
        | Inst::Simd { .. }
        | Inst::SimdTernary { .. }
        | Inst::SimdShuffle { .. }
        | Inst::SimdExtract { .. }
        | Inst::BuiltinUse { .. }
        | Inst::Prefetch { .. } => {}
        Inst::SeqPush { .. }
        | Inst::SeqPop { .. }
        | Inst::SeqTruncate { .. }
        | Inst::Exchange { .. }
        | Inst::Carrier { .. } => {
            out.push(Event::Seal);
            if l.length_checked(inst) {
                out.push(Event::Guard(!l.unproven.contains(&gi)));
            }
            // An element `seq.push` moves out is dead, and one `seq.pop` moves into
            // is written whole.
            match *inst {
                Inst::SeqPush { from, .. } => out.extend(elem(from).cloned().map(Event::Open)),
                Inst::SeqPop { to, .. } => out.extend(elem(to).cloned().map(Event::Close)),
                _ => {}
            }
        }
        _ => out.push(Event::Seal),
    }
    // A failure edge leaves the block: before the instruction, or after a drop's own
    // events (the drop happened). Either way no element may be dead across it.
    if inst.fail(b).is_some() {
        if matches!(inst, Inst::Drop { .. }) {
            out.push(Event::Seal);
        } else if out.first() != Some(&Event::Seal) {
            out.insert(0, Event::Seal);
        }
    }
}

/// The hole a block's prefix leaves open, as the ledger tracks it.
#[derive(Default)]
pub(in crate::wf) struct Hole(Option<Pl>);

impl Hole {
    /// Apply `e`, or the refusal it meets.
    pub(in crate::wf) fn apply(&mut self, e: &Event) -> Result<(), Refusal> {
        let open = |h: &Option<Pl>| h.as_ref().map(|p| format!("{p:?}"));
        match e {
            Event::Open(k) => {
                refuse(self.0.is_none(), Kind::ElementHole, || {
                    format!(
                        "an element place dies while {} is dead",
                        open(&self.0).unwrap()
                    )
                })?;
                self.0 = Some(k.clone());
            }
            Event::Close(k) => match &self.0 {
                Some(h) if covers(k, h) => self.0 = None,
                Some(_) => refuse(false, Kind::ElementHole, || {
                    format!(
                        "an element is written while {} is dead",
                        open(&self.0).unwrap()
                    )
                })?,
                None => {}
            },
            Event::Walk(k) => {
                let through = self.0.as_ref().is_some_and(|h| !covers(k, h));
                refuse(!through, Kind::ElementHole, || {
                    format!(
                        "an element is reached while {} is dead",
                        open(&self.0).unwrap()
                    )
                })?;
            }
            Event::Elem | Event::Seal => {
                refuse(self.0.is_none(), Kind::ElementHole, || {
                    format!("element place {} is dead here", open(&self.0).unwrap())
                })?;
            }
            Event::Strand => refuse(false, Kind::ElementHole, || {
                "a ranged move out of an owning carrier's elements leaves them dead".into()
            })?,
            Event::Guard(ok) => refuse(*ok, Kind::LenWord, || {
                "an owning carrier's length or storage changes outside a proven closed \
                 length instruction"
                    .into()
            })?,
        }
        Ok(())
    }

    /// The block ends: no element may be dead across its edges.
    pub(in crate::wf) fn end(&self) -> Result<(), Refusal> {
        refuse(self.0.is_none(), Kind::ElementHole, || {
            format!(
                "element place {:?} is dead at the block's end",
                self.0.as_ref().unwrap()
            )
        })
    }
}

/// Check every block of `b` against the ledger `l` supplies.
pub(super) fn check(b: &Body, l: &Ledger, budget: &Debit<'_>) -> Result<(), Error> {
    if !l.any() {
        return Ok(());
    }
    let scratch = budget.scratch();
    let mut out = Vec::new();
    for (bi, block) in b.blocks.iter().enumerate() {
        scratch.check()?;
        let insts = block.insts.get(&b.insts).unwrap_or_default();
        let first = block.insts.start as usize;
        let mut hole = Hole::default();
        for (k, inst) in insts.iter().enumerate() {
            events(b, l, first + k, inst, &mut out);
            for e in &out {
                hole.apply(e)
                    .map_err(|r| Error::Own(r.within(format_args!("i{k}")).in_block(bi)))?;
            }
        }
        hole.end().map_err(|r| Error::Own(r.in_block(bi)))?;
    }
    Ok(())
}
