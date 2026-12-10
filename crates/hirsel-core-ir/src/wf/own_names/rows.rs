//! A row's borrow words, proven apart by the body that fills them (COREIR-OWNERSHIP
//! R5; spec §3.4, §3.6). A callee reads two words of a row it is handed as
//! pointing apart ([`held`]), as a `scoped fn`'s code reads its environment. The
//! body that puts borrows into a row proves that when the row leaves its sight: its
//! place is a call's argument (an address, or a pointer to it), a pointer to it is
//! stored (into a parameter's place, a `dest`, or a word of another row) or
//! returned, or it lies in a parameter's place when the body leaves. There every
//! pointer word's [`held`] meets no other borrow word's: the words of one row are
//! held to what two arguments of one call are.
//!
//! The check is flow-insensitive, as `Stored(w)` is: each word holds what any put in
//! the body gives it. Words in two cases of one variant never live together, and a
//! call that kept one anchor in both words proved them apart when it returned.

use super::origins::{Fills, coarsen, held, traced};
use super::*;
use hirsel_core_layout::FieldTy;

/// How the pair rule holds a borrow word: two pointer words, or a pointer word and
/// a view, point apart; two views may overlap.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Word {
    Pointer,
    View,
}

/// The borrow words (spec §3.4), the one list of them. A pointer word is written
/// through: a pointer to a place, node or carrier storage, a `Dest` or a `Writer`
/// frame pointer. A `View` field, and a `scoped fn`, whose environment its code
/// receives as a `view`, are read through.
fn word(m: &Module, f: &FieldTy) -> Option<Word> {
    match f {
        FieldTy::Ptr(pt) => matches!(
            m.pointees.get(pt.0 as usize),
            Some(Pointee::Place(_) | Pointee::Node(_) | Pointee::Storage(_))
        )
        .then_some(Word::Pointer),
        FieldTy::Dest | FieldTy::Writer => Some(Word::Pointer),
        FieldTy::View(_) | FieldTy::ScopedFn(_) => Some(Word::View),
        _ => None,
    }
}

/// Row `t`'s borrow words below the steps `at`, its inline rows' included.
fn words(
    m: &Module,
    t: TypeId,
    at: &mut Steps,
    out: &mut Vec<(Steps, Word)>,
    scratch: &Debit<'_>,
) -> Result<(), Error> {
    let Some(row) = m.types.get(t.index()) else {
        return Ok(());
    };
    if matches!(row.repr, hirsel_core_layout::Repr::Compact(_)) || at.len() >= DEEP {
        return Ok(());
    }
    let cases: Vec<(Option<u32>, &[hirsel_core_layout::Field])> = match &row.body {
        hirsel_core_layout::Body::Record(fs) => vec![(None, fs)],
        hirsel_core_layout::Body::Variant(cs) => cs
            .iter()
            .enumerate()
            .map(|(c, k)| (Some(c as u32), &k.fields[..]))
            .collect(),
    };
    scratch.allocation::<(Option<u32>, usize)>(cases.len())?;
    for (case, fields) in cases {
        for (f, field) in fields.iter().enumerate() {
            scratch.check()?;
            at.push(match case {
                None => (0, f as u32, 0),
                Some(c) => (1, c, f as u32),
            });
            if let Some(k) = word(m, &field.ty) {
                scratch.reserve(out, 1)?;
                scratch.allocation::<(u8, u32, u32)>(at.len())?;
                out.push((at.clone(), k));
            } else if let FieldTy::Inline(r) = field.ty {
                words(m, TypeId(r.0), at, out, scratch)?;
            }
            at.pop();
        }
    }
    Ok(())
}

/// Refuse a body whose row leaves it with a pointer word that may point where
/// another of the row's borrow words does (`MutOverlapsArgument`), at the block it
/// leaves in. `n` is the view `fills` was found in, `origins` the loan view's.
pub(super) fn check(
    m: &Module,
    b: &Body,
    n: &Names,
    origins: &[Vec<Pl>],
    fills: &Fills<'_>,
    scratch: &Debit<'_>,
) -> Result<(), Error> {
    let slots = b.slots.len();
    let entry = b.blocks.first().map_or(&[][..], |k| {
        k.params.get(&b.pools.values).unwrap_or_default()
    });
    let mut rows: Vec<(TypeId, Vec<(Steps, Word)>)> = Vec::new();
    // A row of type `t` at `places`, named `what`, leaves the body in block `bi`.
    let mut leaves = |bi: usize, what: &dyn Fn() -> String, places: &[Pl], t: TypeId| {
        let at = match rows.iter().position(|(r, _)| *r == t) {
            Some(at) => at,
            None => {
                let mut ws = Vec::new();
                words(m, t, &mut Vec::new(), &mut ws, scratch)?;
                scratch.reserve(&mut rows, 1)?;
                rows.push((t, ws));
                rows.len() - 1
            }
        };
        let ws = &rows[at].1;
        if ws.len() < 2 || !ws.iter().any(|(_, k)| *k == Word::Pointer) {
            return Ok(());
        }
        for p in places {
            if p.cut || p.steps.len() + ws.iter().map(|(s, _)| s.len()).max().unwrap_or(0) > DEEP {
                continue;
            }
            let mut hs = Vec::new();
            scratch.reserve(&mut hs, ws.len())?;
            for (steps, _) in ws {
                let mut wp = p.clone();
                wp.steps.extend(steps.iter().copied());
                let mut h = Vec::new();
                for (mut q, put) in held(n, fills, &[wp], scratch)? {
                    coarsen(&mut q);
                    for r in traced(origins, slots, std::slice::from_ref(&q), scratch)?.iter() {
                        scratch.reserve(&mut h, 1)?;
                        h.push((r.clone(), put));
                    }
                }
                hs.push(h);
            }
            for (i, (si, ki)) in ws.iter().enumerate() {
                for (j, (sj, kj)) in ws.iter().enumerate().skip(i + 1) {
                    let cases = si
                        .iter()
                        .zip(sj)
                        .find(|(x, y)| x != y)
                        .is_some_and(|(x, y)| x.0 == 1 && y.0 == 1 && x.1 != y.1);
                    if *ki == Word::View && *kj == Word::View || cases {
                        continue;
                    }
                    for (q, x) in &hs[i] {
                        for (r, y) in &hs[j] {
                            scratch.check()?;
                            let kept = x.is_some() && x == y && x.is_some_and(|k| fills.puts[k].2);
                            refuse(!overlap(q, r) || kept, Kind::MutOverlapsArgument, || {
                                format!(
                                    "{}: the row's borrow words {si:?} and {sj:?} may point at one place",
                                    what()
                                )
                            })
                            .map_err(|r| Error::Own(r.in_block(bi)))?;
                        }
                    }
                }
            }
        }
        Ok::<(), Error>(())
    };
    let row = |v: ValueId| match b.values[v.index()] {
        Ty::Ptr(pt) => match m.pointees.get(pt.index()) {
            Some(Pointee::Place(PlaceTy::Declared(t))) => Some(*t),
            _ => None,
        },
        _ => None,
    };
    for (bi, k) in b.blocks.iter().enumerate() {
        let mut out: Vec<Arg> = Vec::new();
        for i in k.insts.get(&b.insts).unwrap_or_default() {
            match *i {
                Inst::Call { call } => {
                    let args = b.calls[call.index()].args.get(&b.pools.args);
                    let args = args.unwrap_or_default();
                    scratch.reserve(&mut out, args.len())?;
                    out.extend_from_slice(args);
                }
                Inst::Closure { env: v, .. } | Inst::Store { value: v, .. } => {
                    scratch.reserve(&mut out, 1)?;
                    out.push(Arg::Value(v));
                }
                _ => {}
            }
        }
        let results = match &b.terminators[bi] {
            Terminator::Return(vs) => vs.get(&b.pools.values).unwrap_or_default(),
            Terminator::Propagate => &[],
            _ => &[],
        };
        if matches!(
            b.terminators[bi],
            Terminator::Return(_) | Terminator::Propagate
        ) {
            scratch.reserve(&mut out, results.len() + entry.len())?;
            out.extend(results.iter().chain(entry).map(|&v| Arg::Value(v)));
        }
        for arg in out {
            match arg {
                Arg::Value(v) => {
                    if let Some(t) = row(v) {
                        leaves(bi, &|| format!("v{}", v.0), &n.vals[v.index()], t)?;
                    }
                }
                Arg::Address(a) => {
                    if let PlaceTy::Declared(t) = b.addresses[a.index()].ty {
                        leaves(bi, &|| format!("a{}", a.0), &n.addrs[a.index()], t)?;
                    }
                }
            }
        }
    }
    Ok(())
}
