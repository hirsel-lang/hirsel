//! Stale borrows and counted uniqueness (COREIR-OWNERSHIP-AND-LIFETIMES §3.1, §3.4,
//! §3.7). A borrow (a `pointer` result, a pointer word read, a pointer block
//! parameter that owns nothing) names places in the loan view ([`loans`]): a
//! pointer read out of a word that is no holder word names, besides itself, what
//! the body stores in that word, and a place under a `lend` copy's destination
//! names its source's place too.
//!
//! A drop, take, consume or `dead` of a place makes stale each borrow whose place
//! lies in it. A borrow whose place strictly holds it stays valid, and a walk
//! through that borrow which reaches the dropped place uses a dropped place. A
//! write over a place, `set_case`, `grow` and the closed length instructions make
//! stale the borrows under it across a `deref` or a case field. A stale borrow is
//! never walked, stored or lent. A word that may hold a stale borrow, and a `lend`
//! copy whose source gave up what it holds, is not read until written again.
//! Nothing writes through a borrow of a `view` parameter's place.
//!
//! A counted node's payload is written, dropped, taken or lent `mut` only where
//! the node is known to have one holder: past the true edge of its `try_unwrap`,
//! or fresh from its `alloc`, until it is shared, stored, given to a call, or
//! consumed.

mod act;
mod places;

use super::*;
use places::*;
use std::collections::HashMap;

const NONE: u32 = u32::MAX;

/// One bit before compaction: a borrow, a word or copy whose source may have died
/// since it was written, that word or copy as still holding what it was written,
/// a dropped place (by its index among those some borrow reaches), that place as
/// reached through one borrow, a counted node.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Id {
    Val(u32),
    Hold(u32),
    /// Its word or copy may still hold what its store or `lend` copy wrote: set
    /// there, cleared by a write over all of it or its slot's `live`.
    Armed(u32),
    Walk(u32),
    /// Borrow `v` reaches dropped place `i`, and it may be dropped where `v`
    /// reaches it. Per borrow, so a join of a borrow with another pointer checks
    /// only the paths the borrow came along.
    Through(u32, u32),
    Node(u32),
}

/// What acts on one address set, clear and check.
struct At<I> {
    /// A drop, take or move of it sets these.
    full: Vec<I>,
    /// A write over it sets these and clears `clear`.
    deep: Vec<I>,
    /// What lies in the payload of a case, by case: a write over it sets these,
    /// but a `set_case` of that case writes only the tag and leaves them.
    cased: Vec<(u32, I)>,
    clear: Vec<I>,
    /// A use of it is refused when one of these holds is set and armed (an
    /// armed bit `NONE` is always set).
    hold: Vec<(I, I)>,
    /// A write of it is the store or `lend` copy of these holds: it arms them.
    arm: Vec<I>,
    /// A use or drop of it is refused when one of these is set.
    walk: Vec<I>,
    /// A counted payload: a write or drop needs one of these nodes clear.
    payload: Option<Vec<I>>,
    /// Its walk starts from a borrow of a `view` parameter's place.
    shared: bool,
}

impl<I> Default for At<I> {
    fn default() -> Self {
        At {
            full: Vec::new(),
            deep: Vec::new(),
            cased: Vec::new(),
            clear: Vec::new(),
            hold: Vec::new(),
            arm: Vec::new(),
            walk: Vec::new(),
            payload: None,
            shared: false,
        }
    }
}

#[derive(Default)]
pub(in crate::wf) struct Stale {
    /// The state index of the first bit.
    pub(in crate::wf) at: usize,
    pub(in crate::wf) width: usize,
    /// The first node bit (`1` = the node may have another holder).
    nodes: usize,
    /// Per value: its stale bit, its node bit (`NONE` if none).
    bit: Vec<u32>,
    node: Vec<u32>,
    /// Per value: whether it is a fresh node, with one holder when defined.
    fresh: Vec<bool>,
    addrs: HashMap<usize, At<u32>>,
    /// Per consumed value, per slot: the bits its consume, `dead` sets.
    consumes: HashMap<usize, Vec<u32>>,
    deads: HashMap<usize, Vec<u32>>,
    /// Per slot: the bits its `live` clears.
    begins: HashMap<usize, Vec<u32>>,
    /// Per call argument, shared or stored value: the nodes it may reach.
    escapes: HashMap<Arg, Vec<u32>>,
    /// Per `mut` borrow argument into a payload: the nodes one of which must be clear.
    muts: HashMap<usize, Vec<u32>>,
    /// Per edge: the nodes it clears, then (argument bit, parameter bit, the
    /// parameter's bit when the argument has none).
    edges: HashMap<usize, (Vec<u32>, Vec<(u32, u32, u8)>)>,
    /// Per borrow: its places as reached through it, each taken from its dropped
    /// place's bit when the borrow is made.
    defs: HashMap<usize, Vec<(u32, u32)>>,
}

/// Whether a body makes a borrow, has a `view` parameter or holds a counted node:
/// only then does it need the loan view and this analysis.
pub(in crate::wf) fn wanted(m: &Module, b: &Body, views: &[bool]) -> bool {
    views.iter().any(|&v| v)
        || b.values.iter().any(|t| counted(m, t))
        || b.insts.iter().any(|i| match *i {
            Inst::Pointer { .. } => true,
            Inst::Read { result, mode, .. } => {
                mode == ReadMode::Bits && matches!(b.values[result.index()], Ty::Ptr(_))
            }
            _ => false,
        })
}

/// Whether `t` points at a counted node.
fn counted(m: &Module, t: &Ty) -> bool {
    let Ty::Ptr(pt) = *t else { return false };
    matches!(
        m.pointees.get(pt.index()),
        Some(Pointee::Node(
            hirsel_core_layout::FieldTy::Rc(_)
                | hirsel_core_layout::FieldTy::Arc(_)
                | hirsel_core_layout::FieldTy::Shared(_)
        ))
    )
}

fn push<I: PartialEq>(to: &mut Vec<I>, i: I) {
    if !to.contains(&i) {
        to.push(i);
    }
}

impl Stale {
    pub(in crate::wf) fn tracks(&self, v: ValueId) -> bool {
        self.bit.get(v.index()).is_some_and(|&b| b != NONE)
    }
    pub(in crate::wf) fn defines(&self, v: ValueId) -> bool {
        self.tracks(v)
            || self.node.get(v.index()).is_some_and(|&b| b != NONE)
            || self.defs.contains_key(&v.index())
    }
    pub(in crate::wf) fn escapes(&self, arg: Arg) -> bool {
        self.escapes.contains_key(&arg)
    }
    pub(in crate::wf) fn lends_payload(&self, v: ValueId) -> bool {
        self.muts.contains_key(&v.index())
    }
    /// For `own_proof.rs`: each borrow whose stale bit only its own `Define`, a
    /// consume or a `dead` writes, as its value, the bit's state index, and the
    /// values whose consume and the slots whose `dead` set it.
    pub(in crate::wf) fn plain(&self) -> Vec<(usize, usize, Vec<usize>, Vec<usize>)> {
        let mut written = vec![false; self.width];
        let mut mark = |bits: &mut dyn Iterator<Item = u32>| {
            for b in bits {
                written[b as usize] = true;
            }
        };
        for x in self.addrs.values() {
            let cased = x.cased.iter().map(|&(_, b)| b);
            mark(
                &mut x
                    .full
                    .iter()
                    .chain(&x.deep)
                    .chain(&x.clear)
                    .copied()
                    .chain(cased),
            );
        }
        for x in self.begins.values().chain(self.escapes.values()) {
            mark(&mut x.iter().copied());
        }
        for (clears, moves) in self.edges.values() {
            mark(
                &mut clears
                    .iter()
                    .copied()
                    .chain(moves.iter().map(|&(_, to, _)| to)),
            );
        }
        for x in self.defs.values() {
            mark(&mut x.iter().map(|&(to, _)| to));
        }
        let by = |of: &HashMap<usize, Vec<u32>>, b: u32| {
            let mut keys: Vec<usize> = of
                .iter()
                .filter(|(_, bits)| bits.contains(&b))
                .map(|(&k, _)| k)
                .collect();
            keys.sort_unstable();
            keys
        };
        (self.bit.iter().enumerate())
            .filter(|&(_, &b)| b != NONE && !written[b as usize])
            .map(|(v, &b)| {
                (
                    v,
                    self.at + b as usize,
                    by(&self.consumes, b),
                    by(&self.deads, b),
                )
            })
            .collect()
    }
    /// Every node may have another holder until a `try_unwrap` or `alloc` says not.
    pub(in crate::wf) fn init(&self, init: &mut [u8]) {
        for s in &mut init[self.at + self.nodes..self.at + self.width] {
            *s = 1;
        }
    }
    /// Edge `e`: its `try_unwrap` true edge's node has one holder, and each
    /// parameter takes its argument's bits.
    pub(in crate::wf) fn transfer(&self, now: &mut [u8], e: EdgeId) {
        let Some((clears, moves)) = self.edges.get(&e.index()) else {
            return;
        };
        for &b in clears {
            now[self.at + b as usize] = 0;
        }
        // A parallel move: every source is read before any parameter is written.
        let read = |&(from, _, other): &(u32, u32, u8)| {
            if from == NONE {
                other
            } else {
                now[self.at + from as usize]
            }
        };
        let mut small = [0u8; 8];
        let mut large = Vec::new();
        let got: &[u8] = if moves.len() <= small.len() {
            for (g, m) in small.iter_mut().zip(moves) {
                *g = read(m);
            }
            &small[..moves.len()]
        } else {
            large.extend(moves.iter().map(read));
            &large
        };
        for (&g, &(_, to, _)) in got.iter().zip(moves) {
            now[self.at + to as usize] = g;
        }
    }

    pub(in crate::wf) fn new(
        m: &Module,
        own: &Own<'_>,
        l: &Names,
        scratch: &Debit<'_>,
    ) -> Result<Stale, Error> {
        let b = own.b;
        let slots = own.slots;
        let nv = b.values.len();
        let na = b.addresses.len();
        let modes = &own.modes;
        let entry = b
            .blocks
            .first()
            .and_then(|k| k.params.get(&b.pools.values))
            .unwrap_or_default();
        let counted = |v: usize| counted(m, &b.values[v]);
        let lent = |v: usize| {
            matches!(b.values[v], Ty::Ptr(_))
                && matches!(modes.mode[v], modes::Mode::Plain | modes::Mode::Other)
        };
        let mut ctx = Sources {
            l,
            slots,
            read_of: Vec::new(),
            stores: Vec::new(),
            lends: Vec::new(),
            view: Vec::new(),
        };
        scratch.reserve(&mut ctx.view, nv)?;
        ctx.view.resize(nv, false);
        for (k, v) in entry.iter().enumerate() {
            ctx.view[v.index()] = own.views.get(k).copied().unwrap_or(false);
        }
        scratch.reserve(&mut ctx.read_of, nv)?;
        ctx.read_of.resize(nv, NONE);
        // The borrows: what a `pointer`, a pointer word read or a block parameter gives.
        let mut borrow = Vec::new();
        scratch.reserve(&mut borrow, nv)?;
        borrow.resize(nv, false);
        for k in b.blocks.iter().skip(1) {
            for p in k.params.get(&b.pools.values).unwrap_or_default() {
                borrow[p.index()] = lent(p.index());
            }
        }
        // What the acts reach: addresses dropped, written and used, values consumed.
        let (mut dropped, mut written, mut used) = (Vec::new(), Vec::new(), Vec::new());
        for x in [&mut dropped, &mut written, &mut used] {
            scratch.reserve(x, na)?;
            x.resize(na, false);
        }
        let mut consumed = Vec::new();
        let mut sites: Vec<Arg> = Vec::new();
        let mut muts: Vec<usize> = Vec::new();
        let mut unwraps: HashMap<usize, usize> = HashMap::new();
        let mut acts = Vec::new();
        for i in &b.insts {
            scratch.check()?;
            own.acts(m, i, &mut acts);
            for act in &acts {
                match *act {
                    Act::Drop(a) => dropped[a.index()] = true,
                    Act::Write(a) | Act::Retag(a, _) | Act::ResultWrite(a) | Act::Invalidate(a) => {
                        written[a.index()] = true
                    }
                    Act::Use(a) => used[a.index()] = true,
                    Act::Consume(v) if modes.owned(v) => {
                        scratch.reserve(&mut consumed, 1)?;
                        consumed.push(v.index());
                    }
                    _ => {}
                }
            }
            match *i {
                Inst::Pointer { result, .. } if lent(result.index()) => {
                    borrow[result.index()] = true;
                }
                Inst::Read {
                    result,
                    address,
                    mode: ReadMode::Bits,
                } if lent(result.index()) => {
                    borrow[result.index()] = true;
                    let r = result.index();
                    if l.vals[r].iter().any(|p| p.root == slots + r) {
                        ctx.read_of[r] = address.0;
                    }
                }
                Inst::Store { address, value } => {
                    if lent(value.index()) && !l.vals[value.index()].is_empty() {
                        scratch.reserve(&mut ctx.stores, 1)?;
                        ctx.stores.push((address.index(), value.index()));
                    }
                    if counted(value.index()) {
                        scratch.reserve(&mut sites, 1)?;
                        sites.push(Arg::Value(value));
                    }
                }
                Inst::Copy {
                    to,
                    from,
                    transfer: Transfer::Lend,
                    ..
                } => {
                    scratch.reserve(&mut ctx.lends, 1)?;
                    ctx.lends.push((to.index(), from.index()));
                }
                Inst::Share { node, .. } => {
                    scratch.reserve(&mut sites, 1)?;
                    sites.push(Arg::Value(node));
                }
                Inst::TryUnwrap { result, node, .. } => {
                    scratch.allocation::<(usize, usize)>(1)?;
                    unwraps.insert(result.index(), node.index());
                }
                Inst::Call { call } => {
                    let site = &b.calls[call.index()];
                    let sig = &m.signatures[site.signature.index()];
                    let dest = usize::from(sig.dest.is_some());
                    let skip = usize::from(matches!(site.callee, Callee::Closure(_)));
                    let args = site.args.get(&b.pools.args).unwrap_or_default();
                    scratch.reserve(&mut sites, args.len())?;
                    for (k, &arg) in args.iter().enumerate() {
                        sites.push(arg);
                        let param = k.checked_sub(dest).and_then(|k| sig.params.get(k + skip));
                        if let (
                            Arg::Value(v),
                            Some(Param::Borrow {
                                loan: Loan::Mut, ..
                            }),
                        ) = (arg, param)
                        {
                            scratch.reserve(&mut muts, 1)?;
                            muts.push(v.index());
                        }
                    }
                }
                _ => {}
            }
        }
        // Each borrow's places, and each word's or copy's: what kills reach.
        let mut vals: ByRoot<Id> = ByRoot::new();
        let mut shared = Vec::new();
        scratch.reserve(&mut shared, nv)?;
        shared.resize(nv, false);
        let mut out = Vec::new();
        for v in 0..nv {
            if !matches!(b.values[v], Ty::Ptr(_)) {
                continue;
            }
            scratch.check()?;
            out.clear();
            for o in &l.vals[v] {
                ctx.resolve(o, 3, &mut out, &mut shared[v]);
            }
            if borrow[v] {
                for o in out.drain(..) {
                    vals.push(o, Id::Val(v as u32), scratch)?;
                }
            }
        }
        // Each word's or copy's targets; what it may hold goes to `held`.
        let mut holds: Vec<&[Pl]> = Vec::new();
        let mut held: ByRoot<(u32, bool)> = ByRoot::new();
        scratch.reserve(&mut holds, ctx.stores.len() + ctx.lends.len())?;
        for &(a, v) in &ctx.stores {
            out.clear();
            let mut sink = false;
            for o in &l.vals[v] {
                ctx.resolve(o, 3, &mut out, &mut sink);
            }
            for o in out.drain(..) {
                held.push(o, (holds.len() as u32, false), scratch)?;
            }
            holds.push(&l.addrs[a]);
        }
        for &(to, from) in &ctx.lends {
            for o in &l.addrs[from] {
                held.push(o.clone(), (holds.len() as u32, true), scratch)?;
            }
            holds.push(&l.addrs[to]);
        }
        let mut targets: ByRoot<u32> = ByRoot::new();
        for (e, ts) in holds.iter().enumerate() {
            for t in ts.iter() {
                targets.push(t.clone(), e as u32, scratch)?;
            }
        }
        // The addresses whose walk starts from each borrow.
        let mut based: HashMap<usize, Vec<usize>> = HashMap::new();
        for (a, base) in modes.base.iter().enumerate() {
            if let Some(v) = base.filter(|v| borrow[v.index()]) {
                scratch.allocation::<usize>(1)?;
                based.entry(v.index()).or_default().push(a);
            }
        }
        // A place of a slot or a pointer parameter, with no `deref`: one the drop
        // flow tracks through every borrow and join, with its drop flags.
        let params: Vec<usize> = entry.iter().map(|v| slots + v.index()).collect();
        let named = |p: &Pl| {
            (p.root < slots || params.contains(&p.root))
                && !p.steps.iter().any(|&(k, ..)| matches!(k, 6 | 7))
        };
        // A write of `p` ends what lies under it; what lies in a case's payload,
        // a `set_case` of another case ends too.
        let deep = |x: &mut At<Id>, o: &Pl, p: &Pl, id: Id| match o.steps.get(p.steps.len()) {
            Some(&(1, case, _)) => {
                if !x.cased.contains(&(case, id)) {
                    x.cased.push((case, id));
                }
            }
            _ => push(&mut x.deep, id),
        };
        let mut at: HashMap<usize, At<Id>> = HashMap::new();
        // Each dropped place some borrow overlaps without being freed by its drop,
        // by index: its `Walk` bit, and per borrow its `Through` bit.
        let mut wplaces: Vec<Pl> = Vec::new();
        let mut windex: HashMap<Pl, u32> = HashMap::new();
        let mut through_of: Vec<Vec<u32>> = Vec::new();
        for a in 0..na {
            scratch.check()?;
            if !(dropped[a] || written[a] || used[a]) {
                continue;
            }
            let mut x = At::<Id>::default();
            // The borrow the walk starts from points at the place it reaches, so it
            // lies in no part of it, whichever of its places each is on this path.
            let walk = modes.base[a].map(|v| Id::Val(v.0));
            for p in &l.addrs[a] {
                let mut walkers = Vec::new();
                for (o, id) in vals.at(p.root) {
                    let other = walk != Some(*id);
                    if dropped[a] && freed(o, p) {
                        if other {
                            push(&mut x.full, *id);
                        }
                    } else if dropped[a] && !p.cut && !named(p) && overlap(o, p) {
                        push(&mut walkers, *id);
                    }
                    if written[a] && other && under(o, p) {
                        deep(&mut x, o, p, *id);
                    }
                }
                for (o, (e, lend)) in held.at(p.root) {
                    let hit = if *lend { overlap(o, p) } else { freed(o, p) };
                    if dropped[a] && hit {
                        push(&mut x.full, Id::Hold(*e));
                    }
                    if written[a] && !lend && under(o, p) {
                        deep(&mut x, o, p, Id::Hold(*e));
                    }
                }
                for (t, e) in targets.at(p.root) {
                    if used[a] && overlap(p, t) {
                        push(&mut x.hold, (Id::Hold(*e), Id::Armed(*e)));
                    }
                }
                // A drop of a place a borrow reaches and its drop does not free: the
                // walks through the borrow that reach it.
                if walkers.is_empty() {
                    continue;
                }
                let i = match windex.get(p) {
                    Some(&i) => i,
                    None => {
                        let i = wplaces.len() as u32;
                        scratch.allocation::<Pl>(1)?;
                        wplaces.push(p.clone());
                        windex.insert(p.clone(), i);
                        through_of.push(Vec::new());
                        i
                    }
                };
                push(&mut x.full, Id::Walk(i));
                for id in walkers {
                    let Id::Val(v) = id else { continue };
                    let through = Id::Through(v, i);
                    push(&mut x.full, through);
                    scratch.allocation::<u32>(1)?;
                    push(&mut through_of[i as usize], v);
                    // An address the borrow reaches whose bytes are the dropped place's;
                    // a word the dropped place lies behind a `deref` of is not.
                    for &w in based.get(&(v as usize)).into_iter().flatten() {
                        if (used[w] || dropped[w])
                            && l.addrs[w]
                                .iter()
                                .any(|q| q.root == p.root && overlap(q, p) && !freed(p, q))
                        {
                            let y = at.entry(w).or_default();
                            push(&mut y.walk, through);
                        }
                    }
                }
            }
            if written[a] {
                // A walk through a `deref` of a slot that holds a `lend` copy of a
                // `view` parameter's place writes what the view reaches (spec
                // §3.4, A4). Writing the slot itself is not one. A `mut`
                // parameter filled by such a copy is not checked here: clone glue
                // fills one and re-points its storage before it writes.
                let mut lent = Vec::new();
                for p in l.addrs[a]
                    .iter()
                    .filter(|p| p.root < slots && p.steps.iter().any(|&(k, ..)| matches!(k, 6 | 7)))
                {
                    let mut sink = false;
                    ctx.resolve(p, 1, &mut lent, &mut sink);
                }
                x.shared = modes.base[a].is_some_and(|v| shared[v.index()])
                    || lent.iter().any(|p| {
                        p.steps.iter().any(|&(k, ..)| matches!(k, 6 | 7))
                            && p.root.checked_sub(slots).is_some_and(|r| {
                                ctx.view.get(r).copied().unwrap_or(false)
                                    && !l.addrs[a].iter().any(|q| q.root == p.root)
                            })
                    });
            }
            let y = at.entry(a).or_default();
            y.full.extend(x.full);
            y.deep.extend(x.deep);
            y.cased.extend(x.cased);
            y.hold.extend(x.hold);
            y.shared = x.shared;
        }
        // A write of one place that covers a dropped place, or its slot's `live`,
        // ends its drop, as reached through every borrow; one that covers every
        // place a word or copy may be ends what it may hold. A write that may be of
        // one place or another ends nothing.
        let ended = |i: u32| {
            std::iter::once(Id::Walk(i)).chain(
                through_of[i as usize]
                    .iter()
                    .map(move |&v| Id::Through(v, i)),
            )
        };
        let mut begins: HashMap<usize, Vec<Id>> = HashMap::new();
        for (i, p) in wplaces.iter().enumerate() {
            if p.root < slots {
                let ends = begins.entry(p.root).or_default();
                for id in ended(i as u32) {
                    scratch.allocation::<Id>(1)?;
                    push(ends, id);
                }
            }
        }
        for (e, ts) in holds.iter().enumerate() {
            if let Some(t) = ts.first()
                && t.root < slots
                && ts.iter().all(|u| u.root == t.root)
            {
                scratch.allocation::<Id>(2)?;
                let ends = begins.entry(t.root).or_default();
                push(ends, Id::Hold(e as u32));
                push(ends, Id::Armed(e as u32));
            }
        }
        for a in (0..na).filter(|&a| written[a]) {
            let [w] = &l.addrs[a][..] else { continue };
            let mut clear = Vec::new();
            for (i, p) in wplaces.iter().enumerate() {
                if covers(m, b, w, p) {
                    clear.extend(ended(i as u32));
                }
            }
            for (e, ts) in holds.iter().enumerate() {
                if !ts.is_empty() && ts.iter().all(|t| covers(m, b, w, t)) {
                    clear.push(Id::Hold(e as u32));
                    clear.push(Id::Armed(e as u32));
                }
            }
            if !clear.is_empty() {
                scratch.allocation::<Id>(clear.len())?;
                let y = at.entry(a).or_default();
                for id in clear {
                    push(&mut y.clear, id);
                }
            }
        }
        // Each word's store and copy's `lend` arms it.
        for (e, &(a, _)) in ctx.stores.iter().chain(&ctx.lends).enumerate() {
            scratch.allocation::<Id>(1)?;
            push(&mut at.entry(a).or_default().arm, Id::Armed(e as u32));
        }
        // What a consume of an owner, and a slot's `dead`, ends.
        let kills = |places: &mut dyn Iterator<Item = &Pl>| {
            let mut ids = Vec::new();
            for p in places {
                for (o, id) in vals.at(p.root) {
                    if inside(o, p) {
                        push(&mut ids, *id);
                    }
                }
                for (o, (e, lend)) in held.at(p.root) {
                    if if *lend { overlap(o, p) } else { inside(o, p) } {
                        push(&mut ids, Id::Hold(*e));
                    }
                }
            }
            ids
        };
        let mut consumes: HashMap<usize, Vec<Id>> = HashMap::new();
        for &v in &consumed {
            scratch.check()?;
            let ids = kills(&mut l.vals[v].iter());
            scratch.allocation::<Id>(ids.len() + 1)?;
            consumes.insert(v, ids);
        }
        let mut deads: HashMap<usize, Vec<Id>> = HashMap::new();
        for i in &b.insts {
            if let Inst::StorageDead { slot } = *i {
                let whole = Pl {
                    root: slot.index(),
                    steps: vec![],
                    cut: false,
                };
                let ids = kills(&mut std::iter::once(&whole));
                scratch.allocation::<Id>(ids.len())?;
                deads.insert(slot.index(), ids);
            }
        }
        // Counted payloads, and the nodes whose single holder lets them be written.
        let mut nodes: ByRoot<u32> = ByRoot::new();
        for v in (0..nv).filter(|&v| counted(v)) {
            for o in &l.vals[v] {
                nodes.push(o.clone(), v as u32, scratch)?;
            }
        }
        let payload = |places: &[Pl]| -> Option<Vec<Id>> {
            let mut found = None;
            for p in places {
                for i in 0..p.steps.len() {
                    let opens = p.steps[i] == (0, 1, 0)
                        && match i.checked_sub(1) {
                            Some(d) => matches!(p.steps[d], (6 | 7, n, _) if n != 0),
                            None => p.root >= slots && counted(p.root - slots),
                        };
                    if !opens {
                        continue;
                    }
                    let ids: &mut Vec<Id> = found.get_or_insert_with(Vec::new);
                    let before = &p.steps[..i];
                    for (o, h) in nodes.at(p.root) {
                        if o.steps == before || (o.cut && before.starts_with(&o.steps)) {
                            push(ids, Id::Node(*h));
                        }
                    }
                }
            }
            found
        };
        let mut mut_nodes: HashMap<usize, Vec<Id>> = HashMap::new();
        for (&a, x) in at.iter_mut() {
            if written[a] || dropped[a] {
                x.payload = payload(&l.addrs[a]);
            }
        }
        for &v in &muts {
            if let Some(ids) = payload(&l.vals[v]) {
                scratch.allocation::<Id>(ids.len() + 1)?;
                mut_nodes.insert(v, ids);
            }
        }
        let any_payload = !mut_nodes.is_empty() || at.values().any(|x| x.payload.is_some());
        // What each escape reaches: a node value meets the nodes it may be, any
        // other the nodes whose holder words lie in its places.
        let mut escapes: HashMap<Arg, Vec<Id>> = HashMap::new();
        if any_payload {
            for &arg in &sites {
                scratch.check()?;
                let (places, node) = match arg {
                    Arg::Value(v) if matches!(b.values[v.index()], Ty::Ptr(_)) => {
                        (&l.vals[v.index()], counted(v.index()))
                    }
                    Arg::Value(_) => continue,
                    Arg::Address(a) => (&l.addrs[a.index()], false),
                };
                let mut ids = Vec::new();
                for (o, h) in &nodes.all {
                    let meets = places.iter().any(|p| {
                        if node {
                            overlap(o, p)
                        } else {
                            o.root == p.root && o.steps.starts_with(&p.steps)
                        }
                    });
                    if meets {
                        push(&mut ids, Id::Node(*h));
                    }
                }
                if !ids.is_empty() {
                    scratch.allocation::<Id>(ids.len() + 1)?;
                    escapes.insert(arg, ids);
                }
            }
            for &v in &consumed {
                if counted(v) {
                    consumes.entry(v).or_default().push(Id::Node(v as u32));
                }
            }
        }
        // Compact: a borrow's bit where some act ends it; a word's, copy's or
        // dropped place's where some act sets it and some use checks it.
        let mut set: std::collections::HashSet<Id> = Default::default();
        let mut checked: std::collections::HashSet<Id> = Default::default();
        for x in at.values() {
            set.extend(
                x.full
                    .iter()
                    .chain(&x.deep)
                    .chain(x.cased.iter().map(|(_, id)| id)),
            );
            set.extend(&x.arm);
            checked.extend(x.hold.iter().flat_map(|(h, a)| [h, a]).chain(&x.walk));
        }
        // A borrow's walk bit is taken from its place's when the borrow is made.
        let walked: Vec<Id> = checked
            .iter()
            .filter_map(|id| match *id {
                Id::Through(_, w) => Some(Id::Walk(w)),
                _ => None,
            })
            .collect();
        checked.extend(walked);
        set.extend(consumes.values().chain(deads.values()).flatten());
        let mut st = Stale::default();
        let mut bits: HashMap<Id, u32> = HashMap::new();
        let mut width = 0u32;
        scratch.reserve(&mut st.bit, nv)?;
        st.bit.resize(nv, NONE);
        for v in 0..nv {
            if set.contains(&Id::Val(v as u32)) {
                st.bit[v] = width;
                bits.insert(Id::Val(v as u32), width);
                width += 1;
            }
        }
        let mut spot: Vec<Id> = set
            .iter()
            .copied()
            .filter(|id| !matches!(id, Id::Val(_)) && checked.contains(id))
            .collect();
        spot.sort_by_key(|id| match *id {
            Id::Hold(e) => (0, e, 0),
            Id::Armed(e) => (0, e, 1),
            Id::Walk(w) => (1, w, 0),
            Id::Through(v, w) => (2, w, v),
            Id::Val(v) | Id::Node(v) => (3, v, 0),
        });
        scratch.allocation::<(Id, u32)>(spot.len() + nv)?;
        for id in spot {
            bits.insert(id, width);
            width += 1;
        }
        st.nodes = width as usize;
        scratch.reserve(&mut st.node, nv)?;
        st.node.resize(nv, NONE);
        if any_payload {
            scratch.reserve(&mut st.fresh, nv)?;
            st.fresh.resize(nv, false);
            for v in (0..nv).filter(|&v| counted(v)) {
                st.node[v] = width;
                bits.insert(Id::Node(v as u32), width);
                width += 1;
            }
            for i in &b.insts {
                if let Inst::Alloc { result, .. } = *i {
                    st.fresh[result.index()] = true;
                }
            }
        }
        st.width = width as usize;
        let map = |ids: &[Id]| -> Vec<u32> {
            ids.iter().filter_map(|id| bits.get(id).copied()).collect()
        };
        for (a, x) in at {
            let y = At {
                full: map(&x.full),
                deep: map(&x.deep),
                cased: x
                    .cased
                    .iter()
                    .filter_map(|&(c, id)| Some((c, *bits.get(&id)?)))
                    .collect(),
                clear: map(&x.clear),
                hold: x
                    .hold
                    .iter()
                    .filter_map(|(h, a)| {
                        Some((*bits.get(h)?, bits.get(a).copied().unwrap_or(NONE)))
                    })
                    .collect(),
                arm: map(&x.arm),
                walk: map(&x.walk),
                payload: x.payload.as_deref().map(map),
                shared: x.shared,
            };
            let empty = y.full.is_empty()
                && y.deep.is_empty()
                && y.cased.is_empty()
                && y.clear.is_empty()
                && y.hold.is_empty()
                && y.arm.is_empty()
                && y.walk.is_empty()
                && y.payload.is_none()
                && !y.shared;
            if !empty {
                scratch.allocation::<At<u32>>(1)?;
                st.addrs.insert(a, y);
            }
        }
        let keep = |from: HashMap<usize, Vec<Id>>| -> HashMap<usize, Vec<u32>> {
            from.into_iter()
                .map(|(k, ids)| (k, map(&ids)))
                .filter(|(_, ids)| !ids.is_empty())
                .collect()
        };
        st.consumes = keep(consumes);
        st.deads = keep(deads);
        st.begins = keep(begins);
        st.muts = mut_nodes
            .into_iter()
            .map(|(k, ids)| (k, map(&ids)))
            .collect();
        st.escapes = escapes.into_iter().map(|(k, ids)| (k, map(&ids))).collect();
        for (w, vs) in through_of.iter().enumerate() {
            let w = w as u32;
            let Some(&from) = bits.get(&Id::Walk(w)) else {
                continue;
            };
            for &v in vs {
                if let Some(&to) = bits.get(&Id::Through(v, w)) {
                    scratch.allocation::<(u32, u32)>(1)?;
                    st.defs.entry(v as usize).or_default().push((to, from));
                }
            }
        }
        for (e, edge) in b.edges.iter().enumerate() {
            let mut moves = Vec::new();
            for (a, p) in ptr_args(b, edge) {
                let (a, p) = (a.index(), p.index());
                if st.bit[p] != NONE {
                    moves.push((st.bit[a], st.bit[p], 0));
                }
                for (w, vs) in through_of.iter().enumerate() {
                    let w = w as u32;
                    if !vs.contains(&(p as u32)) {
                        continue;
                    }
                    if let Some(&to) = bits.get(&Id::Through(p as u32, w)) {
                        let from = bits.get(&Id::Through(a as u32, w)).copied();
                        moves.push((from.unwrap_or(NONE), to, 0));
                    }
                }
                if st.node[p] != NONE {
                    moves.push((st.node[a], st.node[p], 1));
                }
            }
            if !moves.is_empty() {
                scratch.allocation::<(u32, u32, u8)>(moves.len() + 1)?;
                st.edges.insert(e, (Vec::new(), moves));
            }
        }
        for t in &b.terminators {
            if let Terminator::Branch { condition, yes, .. } = *t
                && let Some(&h) = unwraps.get(&condition.index())
                && st.node[h] != NONE
            {
                scratch.allocation::<u32>(1)?;
                st.edges.entry(yes.index()).or_default().0.push(st.node[h]);
            }
        }
        Ok(st)
    }
}
