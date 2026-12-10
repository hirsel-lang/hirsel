//! Origins of the loan view's roots by value, what a word may hold, and the
//! exclusive `mut` check of a call over them (spec §2.2, §3.4, §3.6).

use super::*;

/// What a body puts into words, `Stored(w)` before its spread (spec §3.4): each
/// pointer store, and each kept borrow of a call (into a `mut` argument or its
/// `dest` view, anywhere in its anchor argument's places, flagged `true`), as the
/// places written and what they may point at; and each `copy`, by address.
pub(super) struct Fills<'n> {
    pub(super) puts: Vec<(&'n [Pl], Vec<Pl>, bool)>,
    copies: Vec<(usize, usize)>,
}

/// The origins of the loan view's roots by value (spec §2.2, §3.4), by value
/// index, and the body's [`Fills`]. A pointer read from a word holds what the
/// word may ([`held`]). A call's anchored result may point anywhere in its anchor
/// arguments' places. `n` is the element walk when the body indexes ([`loans`]),
/// so a word in one field of an indexed element meets no copy into another field;
/// the origins are given coarsened to the loan view's form ([`coarse`]).
pub(super) fn origins<'n>(
    m: &Module,
    b: &Body,
    n: &'n Names,
    scratch: &Debit<'_>,
) -> Result<(Vec<Vec<Pl>>, Fills<'n>), Error> {
    let slots = b.slots.len();
    let own = |v: ValueId| {
        n.vals[v.index()]
            .iter()
            .any(|p| p.root == slots + v.index())
    };
    let anywhere = |ps: &[Pl]| -> Vec<Pl> {
        ps.iter()
            .map(|p| Pl {
                cut: true,
                ..p.clone()
            })
            .collect()
    };
    let mut origins: Vec<Vec<Pl>> = Vec::new();
    let mut reads: Vec<(usize, usize)> = Vec::new();
    let mut fills = Fills {
        puts: Vec::new(),
        copies: Vec::new(),
    };
    for i in &b.insts {
        match *i {
            Inst::Read {
                result,
                address,
                mode: ReadMode::Bits | ReadMode::Take,
            } if matches!(b.values[result.index()], Ty::Ptr(_)) && own(result) => {
                scratch.reserve(&mut reads, 1)?;
                reads.push((result.index(), address.index()));
            }
            Inst::Store { address, value } if matches!(b.values[value.index()], Ty::Ptr(_)) => {
                scratch.reserve(&mut fills.puts, 1)?;
                fills.puts.push((
                    &n.addrs[address.index()],
                    n.vals[value.index()].clone(),
                    false,
                ));
            }
            Inst::Copy { to, from, .. } => {
                scratch.reserve(&mut fills.copies, 1)?;
                fills.copies.push((to.index(), from.index()));
            }
            Inst::Call { call } => {
                let site = &b.calls[call.index()];
                let sig = &m.signatures[site.signature.index()];
                if sig.anchors.is_empty() {
                    continue;
                }
                let args = site.args.get(&b.pools.args).unwrap_or_default();
                let dest = usize::from(sig.dest.is_some());
                let param = |k: u32| -> &'n [Pl] {
                    match (site.callee, k) {
                        (Callee::Closure(c), 0) => &n.addrs[c.index()],
                        (Callee::Closure(_), k) => args
                            .get(dest + k as usize - 1)
                            .map_or(&[], |a| n.places(*a)),
                        (_, k) => args.get(dest + k as usize).map_or(&[], |a| n.places(*a)),
                    }
                };
                for kept in &sig.anchors {
                    let from = anywhere(param(kept.from));
                    scratch.allocation::<Pl>(from.len())?;
                    let into = match kept.into {
                        Held::Param(k) => param(k),
                        Held::Result if dest == 1 => args.first().map_or(&[][..], |a| n.places(*a)),
                        Held::Result => {
                            let results = site.results.get(&b.pools.values).unwrap_or_default();
                            if let Some(&r) = results.first() {
                                if origins.is_empty() {
                                    scratch.reserve(&mut origins, b.values.len())?;
                                    origins.resize_with(b.values.len(), Vec::new);
                                }
                                origins[r.index()].extend(from);
                            }
                            continue;
                        }
                    };
                    scratch.reserve(&mut fills.puts, 1)?;
                    fills.puts.push((into, from, true));
                }
            }
            _ => {}
        }
    }
    if reads.is_empty() {
        return Ok((coarse(origins), fills));
    }
    if origins.is_empty() {
        scratch.reserve(&mut origins, b.values.len())?;
        origins.resize_with(b.values.len(), Vec::new);
    }
    for (r, a) in reads {
        for (p, _) in held(n, &fills, &n.addrs[a], scratch)? {
            let out = &mut origins[r];
            if !out.contains(&p) {
                scratch.reserve(out, 1)?;
                scratch.allocation::<(u8, u32, u32)>(p.steps.len())?;
                out.push(p);
            }
        }
    }
    Ok((coarse(origins), fills))
}

/// What a word at the places `at` may hold in the view `n` (spec §3.4): what the
/// body puts in any word those places may share a byte with, each tagged with its
/// index in `fills.puts`. A `copy` over the word carries what the source's word at
/// the same path holds, or any word of the source when the path is lost. Past
/// those puts, the word names its place and its `deref`, as a `deref` step of an
/// address does (a sequence carrier's data word the carrier's), in a parameter's
/// place too: two words of one place point apart, which the body that fills them
/// proves when their row leaves it ([`rows`](super::rows)).
pub(super) fn held(
    n: &Names,
    fills: &Fills<'_>,
    at: &[Pl],
    scratch: &Debit<'_>,
) -> Result<Vec<(Pl, Option<usize>)>, Error> {
    let meets = |w: &[(Pl, bool)], t: &[Pl]| w.iter().any(|(p, _)| t.iter().any(|q| overlap(p, q)));
    // The word's places, and each copy source's word it may hold: for a copy
    // into `t` with the word at `t·s`, the word `from·s`; when the word's path is
    // lost (`true`), anywhere in the source.
    let mut w: Vec<(Pl, bool)> = Vec::new();
    scratch.reserve(&mut w, at.len())?;
    w.extend(at.iter().map(|p| (p.clone(), false)));
    let mut next = 0;
    while let Some((p, _)) = w.get(next).cloned() {
        scratch.check()?;
        next += 1;
        for &(to, from) in &fills.copies {
            for t in &n.addrs[to] {
                if !overlap(&p, t) {
                    continue;
                }
                let within = t.root == p.root && !t.cut && p.steps.starts_with(&t.steps);
                for f in &n.addrs[from] {
                    let mut q = f.clone();
                    let lost = !within || f.cut;
                    if lost || f.steps.len() + p.steps.len() - t.steps.len() > DEEP {
                        q.cut = true;
                    } else {
                        q.steps.extend(p.steps[t.steps.len()..].iter().copied());
                        q.cut = p.cut;
                    }
                    if !w.iter().any(|(e, _)| *e == q) {
                        scratch.reserve(&mut w, 1)?;
                        scratch.allocation::<(u8, u32, u32)>(q.steps.len())?;
                        w.push((q, lost));
                    }
                }
            }
        }
    }
    let mut out: Vec<(Pl, Option<usize>)> = Vec::new();
    let mut add = |p: Pl, put: Option<usize>| -> Result<(), Error> {
        if !out.iter().any(|(q, k)| *q == p && *k == put) {
            scratch.reserve(&mut out, 1)?;
            scratch.allocation::<(u8, u32, u32)>(p.steps.len())?;
            out.push((p, put));
        }
        Ok(())
    };
    for (p, copied) in &w {
        if *copied {
            add(p.clone(), None)?;
        } else {
            let mut q = p.clone();
            if !q.cut && q.steps.last() == Some(&(2, SeqWord::Data as u32, 0)) {
                q.steps.pop();
            }
            enter(&mut q, 0);
            add(q, None)?;
        }
    }
    for (k, (into, from, _)) in fills.puts.iter().enumerate() {
        scratch.check()?;
        if meets(&w, into) {
            for p in from {
                add(p.clone(), Some(k))?;
            }
        }
    }
    Ok(out)
}

/// The loan view's form of the element walk's places ([`loans`]): each cut at its
/// first `(10, 0, 0)`, some element, keeping every counted node behind it as `(7,
/// node, 0)`, as [`enter`] keeps one past a cut.
fn coarse(mut origins: Vec<Vec<Pl>>) -> Vec<Vec<Pl>> {
    for ps in &mut origins {
        let mut out: Vec<Pl> = Vec::with_capacity(ps.len());
        for mut p in ps.drain(..) {
            coarsen(&mut p);
            if !out.contains(&p) {
                out.push(p);
            }
        }
        *ps = out;
    }
    origins
}

/// One place of the element walk in the loan view's form ([`coarse`]).
pub(super) fn coarsen(p: &mut Pl) {
    if let Some(at) = p.steps.iter().position(|&(k, ..)| k == 10) {
        let behind = p.steps.split_off(at);
        p.cut = true;
        for &(k, node, _) in &behind {
            if matches!(k, 6 | 7) && node != 0 && !p.steps.contains(&(7, node, 0)) {
                p.steps.push((7, node, 0));
            }
        }
    }
}

/// What the places `from` may reach given the loan view's `origins`: each place,
/// and through each root by value the origins of that root, its steps kept after
/// them.
pub(super) fn traced<'n>(
    origins: &[Vec<Pl>],
    slots: usize,
    from: &'n [Pl],
    scratch: &Debit<'_>,
) -> Result<std::borrow::Cow<'n, [Pl]>, Error> {
    let has = |p: &Pl| {
        p.root
            .checked_sub(slots)
            .and_then(|v| origins.get(v))
            .is_some_and(|o| !o.is_empty())
    };
    if !from.iter().any(has) {
        return Ok(std::borrow::Cow::Borrowed(from));
    }
    let mut out = from.to_vec();
    scratch.allocation::<Pl>(out.len())?;
    let mut at = 0;
    while let Some(p) = out.get(at).cloned() {
        scratch.check()?;
        at += 1;
        let Some(os) = p.root.checked_sub(slots).and_then(|v| origins.get(v)) else {
            continue;
        };
        for o in os {
            let mut q = o.clone();
            if !q.cut {
                if q.steps.len() + p.steps.len() > DEEP {
                    q.cut = true;
                } else {
                    q.steps.extend(p.steps.iter().copied());
                    q.cut = p.cut;
                }
            }
            if !out.contains(&q) {
                scratch.reserve(&mut out, 1)?;
                scratch.allocation::<(u8, u32, u32)>(q.steps.len())?;
                out.push(q);
            }
        }
    }
    Ok(std::borrow::Cow::Owned(out))
}

/// Refuse a call whose `mut` argument (a `mut` place, a `mut` borrow, or its
/// destination) may share bytes with what any other argument, or a closure
/// callee, reaches in the loan view `n` ([`loans`], [`traced`]).
pub(in crate::wf) fn check_call(
    m: &Module,
    b: &Body,
    site: &CallSite,
    n: &Names,
    scratch: &Debit<'_>,
) -> Result<(), Error> {
    let sig = &m.signatures[site.signature.index()];
    let args = site.args.get(&b.pools.args).unwrap_or_default();
    let dest = usize::from(sig.dest.is_some());
    let skip = usize::from(matches!(site.callee, Callee::Closure(_)));
    let slots = b.slots.len();
    let mutable = |i: usize, arg: Arg| match (arg, i.checked_sub(dest)) {
        (Arg::Address(_), None) => true,
        (_, None) => false,
        (_, Some(k)) => matches!(
            sig.params[k + skip],
            Param::Address {
                loan: Loan::Mut,
                ..
            } | Param::Borrow {
                loan: Loan::Mut,
                ..
            }
        ),
    };
    if !args.iter().enumerate().any(|(i, &a)| mutable(i, a)) {
        return Ok(());
    }
    let mut reaches = Vec::new();
    scratch.reserve(&mut reaches, args.len())?;
    for &arg in args {
        reaches.push(traced(&n.origins, slots, n.places(arg), scratch)?);
    }
    let callee = match site.callee {
        Callee::Closure(c) => Some((c, traced(&n.origins, slots, &n.addrs[c.index()], scratch)?)),
        _ => None,
    };
    let name = |arg: Arg| match arg {
        Arg::Address(a) => format!("a{}", a.0),
        Arg::Value(v) => format!("v{}", v.0),
    };
    for (i, &arg) in args.iter().enumerate() {
        if !mutable(i, arg) {
            continue;
        }
        for (j, places) in reaches.iter().enumerate() {
            // `rt.zero_bytes(block, at, len)` writes only at `at`, inside `block`
            // (crate docs, "Zero fill").
            if i == j
                || site.callee == Callee::Runtime(RtOp::ZeroBytes) && i.max(j) == 1 && i.min(j) == 0
            {
                continue;
            }
            for p in reaches[i].iter() {
                scratch.check()?;
                refuse(
                    !places.iter().any(|q| overlap(p, q)),
                    Kind::MutOverlapsArgument,
                    || format!("{}: a mut place overlaps argument {j}", name(arg)),
                )
                .map_err(Error::Own)?;
            }
        }
        if let Some((closure_addr, places)) = &callee {
            for p in reaches[i].iter() {
                scratch.check()?;
                let apart = !places.iter().any(|q| overlap(p, q));
                refuse(apart, Kind::MutOverlapsCallee, || {
                    format!(
                        "{}: a mut place overlaps closure callee a{}",
                        name(arg),
                        closure_addr.0
                    )
                })
                .map_err(Error::Own)?;
            }
        }
    }
    Ok(())
}
