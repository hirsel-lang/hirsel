//! Forward must-analysis for value bounds, carrier word equalities, and active
//! variant cases (COREIR-POINTER-PROVENANCE §4).
//!
//! Block entry states intersect predecessors; unvisited blocks start at Top.
//! All allocations and worklist steps are charged to the decode `Debit`.

use super::own_names::{DEEP, Pl, enter, overlap, step};
use super::places::{self, At, Walked};
use super::roots::Roots;
use super::{Error, need};
use crate::decode::Debit;
use crate::*;
use hirsel_core_layout::{Body as RowBody, FieldTy, Layout, RecipeRow, Repr};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

mod analysis;
mod check;
mod closure;
mod helpers;
mod kill;
mod lemmas;
mod readonly;
mod sorted;
#[cfg(test)]
mod tests;
mod trans;

use analysis::Analysis;
use helpers::*;
use lemmas::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum CarrierWord {
    Len,
    Cap,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct MemFacts {
    /// Active variant case: `P` is known to hold case `k`.
    cases: BTreeMap<Pl, (TypeId, u32)>,
    /// `v = case P` where `P` is a variant of `ty`.
    case_vals: BTreeMap<u32, (Pl, TypeId)>,
    /// `Is(v, (C, word))`: value `v` (or constant) equals carrier `C`'s `len` or `cap` word.
    carrier_words: BTreeMap<(Pl, CarrierWord), BTreeSet<Term>>,
    /// Value(s) equal to the current contents of a private `u64` slot.
    slot_u64: BTreeMap<usize, BTreeSet<Term>>,
    /// Pending `grow` result `v` -> `(carrier_pl, new_capacity)`: applied as `Is(cap, C.cap)` on `v != null`.
    pending_grow: BTreeMap<u32, (Pl, Term)>,
    /// May-fact: carrier `P` may hold read-only static storage (`readonly`).
    static_carriers: BTreeMap<Pl, Taint>,
}

/// How a carrier in `MemFacts::static_carriers` may hold static storage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Taint {
    /// The carrier is owned again once this `grow` result is proven non-null.
    grown: Option<u32>,
    /// Its capacity word may be nonzero (a view, or a stated capacity), so no
    /// capacity proof excludes static storage.
    strict: bool,
}

impl MemFacts {
    fn intersect(&mut self, other: &Self) -> bool {
        let mut changed = false;
        self.cases.retain(|k, v| {
            let keep = other.cases.get(k) == Some(v);
            changed |= !keep;
            keep
        });
        self.case_vals.retain(|k, v| {
            let keep = other.case_vals.get(k) == Some(v);
            changed |= !keep;
            keep
        });
        self.carrier_words.retain(|k, vs| {
            let Some(ov) = other.carrier_words.get(k) else {
                changed = true;
                return false;
            };
            let before = vs.len();
            vs.retain(|x| ov.contains(x));
            changed |= vs.len() != before;
            !vs.is_empty()
        });
        self.slot_u64.retain(|k, vs| {
            let Some(ov) = other.slot_u64.get(k) else {
                changed = true;
                return false;
            };
            let before = vs.len();
            vs.retain(|x| ov.contains(x));
            changed |= vs.len() != before;
            !vs.is_empty()
        });
        self.pending_grow.retain(|k, v| {
            let keep = other.pending_grow.get(k) == Some(v);
            changed |= !keep;
            keep
        });
        for (k, o) in &other.static_carriers {
            let merged = match self.static_carriers.get(k) {
                None => *o,
                Some(s) => Taint {
                    grown: s.grown.filter(|g| o.grown == Some(*g)),
                    strict: s.strict || o.strict,
                },
            };
            if self.static_carriers.get(k) != Some(&merged) {
                self.static_carriers.insert(k.clone(), merged);
                changed = true;
            }
        }
        changed
    }

    fn forget_val(&mut self, v: u32) {
        self.case_vals.remove(&v);
        self.pending_grow.remove(&v);
        let tv = Term::Val(v);
        self.pending_grow.retain(|_, (_, cap)| *cap != tv);
        for o in self.static_carriers.values_mut() {
            if o.grown == Some(v) {
                o.grown = None;
            }
        }
        self.carrier_words.retain(|_, vs| {
            vs.remove(&tv);
            !vs.is_empty()
        });
        self.slot_u64.retain(|_, vs| {
            vs.remove(&tv);
            !vs.is_empty()
        });
    }

    fn project_params(&mut self, pairs: &[(u32, u32)]) {
        if pairs.is_empty() {
            return;
        }
        let old_p: BTreeSet<u32> = pairs
            .iter()
            .filter(|&&(a, p)| a != p)
            .map(|&(_, p)| p)
            .collect();
        let snap = self.clone();
        for &p in &old_p {
            self.forget_val(p);
        }
        for &(a, p) in pairs {
            if a == p {
                continue;
            }
            if let Some(cv) = snap.case_vals.get(&a) {
                self.case_vals.insert(p, cv.clone());
            }
            for (k, vs) in &snap.carrier_words {
                if vs.contains(&Term::Val(a)) {
                    self.carrier_words
                        .entry(k.clone())
                        .or_default()
                        .insert(Term::Val(p));
                }
            }
            for (&s, vs) in &snap.slot_u64 {
                if vs.contains(&Term::Val(a)) {
                    self.slot_u64.entry(s).or_default().insert(Term::Val(p));
                }
            }
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct State {
    val: ValueFacts,
    mem: MemFacts,
}

impl State {
    fn intersect(&mut self, other: &Self) -> bool {
        let a = self.val.intersect(&other.val);
        let b = self.mem.intersect(&other.mem);
        a || b
    }
}

fn solve_entry_states(
    analysis: &Analysis<'_>,
    b: &Body,
    scratch: &Debit<'_>,
) -> Result<Vec<Option<State>>, Error> {
    let mut entry: Vec<Option<State>> = Vec::new();
    scratch.reserve(&mut entry, b.blocks.len())?;
    entry.resize(b.blocks.len(), None);
    entry[0] = Some(State::default());

    let mut queue = VecDeque::new();
    let mut in_queue = vec![false; b.blocks.len()];
    queue.push_back(0usize);
    in_queue[0] = true;

    let propagate = |target: usize,
                     edge_state: State,
                     entry: &mut [Option<State>],
                     queue: &mut VecDeque<usize>,
                     in_queue: &mut [bool]| {
        let changed = match &mut entry[target] {
            None => {
                entry[target] = Some(edge_state);
                true
            }
            Some(cur) => cur.intersect(&edge_state),
        };
        if changed && !in_queue[target] {
            in_queue[target] = true;
            queue.push_back(target);
        }
    };

    while let Some(bi) = queue.pop_front() {
        scratch.check()?;
        in_queue[bi] = false;
        let Some(mut st) = entry[bi].clone() else {
            continue;
        };
        let insts = b.blocks[bi].insts.get(&b.insts).unwrap_or_default();
        for inst in insts {
            scratch.check()?;
            if let Some(fail) = inst.fail(b) {
                let mut fail_st = st.clone();
                if matches!(inst, Inst::Call { .. } | Inst::Drop { .. }) {
                    analysis.step_inst(&mut fail_st, inst);
                }
                propagate(fail.index(), fail_st, &mut entry, &mut queue, &mut in_queue);
            }
            analysis.step_inst(&mut st, inst);
        }
        match &b.terminators[bi] {
            Terminator::Jump(e) => {
                let edge = &b.edges[e.index()];
                let mut next = st;
                if edge.args.len != 0 {
                    close_lemmas(&mut next.val, &analysis.adds, &analysis.subs);
                }
                apply_edge_params(b, edge, &mut next);
                propagate(
                    edge.target.index(),
                    next,
                    &mut entry,
                    &mut queue,
                    &mut in_queue,
                );
            }
            Terminator::Branch { condition, yes, no } => {
                for (edge_id, truth) in [(*yes, true), (*no, false)] {
                    let edge = &b.edges[edge_id.index()];
                    let mut next = st.clone();
                    analysis.apply_bool(&mut next, *condition, truth, 8);
                    if next.val.is_contradictory() {
                        continue;
                    }
                    close_lemmas(&mut next.val, &analysis.adds, &analysis.subs);
                    if next.val.is_contradictory() {
                        continue;
                    }
                    analysis.deduce_cases(&mut next);
                    if edge.args.len != 0 {
                        apply_edge_params(b, edge, &mut next);
                        close_lemmas(&mut next.val, &analysis.adds, &analysis.subs);
                    }
                    propagate(
                        edge.target.index(),
                        next,
                        &mut entry,
                        &mut queue,
                        &mut in_queue,
                    );
                }
            }
            Terminator::Switch {
                value,
                arms,
                otherwise,
            } => {
                let arms = arms.get(&b.pools.arms).unwrap_or_default();
                for arm in arms {
                    let edge = &b.edges[arm.edge.index()];
                    let mut next = st.clone();
                    next.val.add_const(value.0, arm.value);
                    if next.val.is_contradictory() {
                        continue;
                    }
                    close_lemmas(&mut next.val, &analysis.adds, &analysis.subs);
                    if next.val.is_contradictory() {
                        continue;
                    }
                    analysis.deduce_cases(&mut next);
                    apply_edge_params(b, edge, &mut next);
                    propagate(
                        edge.target.index(),
                        next,
                        &mut entry,
                        &mut queue,
                        &mut in_queue,
                    );
                }
                let edge = &b.edges[otherwise.index()];
                let mut next = st;
                for arm in arms {
                    next.val.add_ne(Term::Val(value.0), Term::Const(arm.value));
                }
                if !next.val.is_contradictory() {
                    close_lemmas(&mut next.val, &analysis.adds, &analysis.subs);
                    if !next.val.is_contradictory() {
                        analysis.deduce_cases(&mut next);
                        apply_edge_params(b, edge, &mut next);
                        propagate(
                            edge.target.index(),
                            next,
                            &mut entry,
                            &mut queue,
                            &mut in_queue,
                        );
                    }
                }
            }
            Terminator::Raise {
                cleanup: Some(c), ..
            } => {
                propagate(c.index(), st, &mut entry, &mut queue, &mut in_queue);
            }
            Terminator::Return(_)
            | Terminator::Raise { cleanup: None, .. }
            | Terminator::Propagate
            | Terminator::Unreachable => {}
        }
    }
    Ok(entry)
}

/// Run the forward must-analysis on `b` and check Slice 4 clients (`case_field`,
/// inline-array `index`, fixed-place plain `byte`, and `copy`/`move` bounds).
pub(super) fn check(
    m: &Module,
    sig: &Signature,
    b: &Body,
    ats: &[Walked],
    roots: &Roots,
    recipes: &[RecipeRow],
    budget: &Debit<'_>,
) -> Result<(), Error> {
    let scratch = budget.scratch();
    scratch.check()?;
    let analysis = Analysis::new(m, sig, b, ats, roots, recipes, &scratch)?;
    let entry = solve_entry_states(&analysis, b, &scratch)?;

    // Verification pass over all reachable blocks using converged entry states.
    for (bi, state_opt) in entry.into_iter().enumerate() {
        scratch.check()?;
        let Some(mut st) = state_opt else {
            continue;
        };
        let insts = b.blocks[bi].insts.get(&b.insts).unwrap_or_default();
        let needs_verify = insts.iter().any(needs_fact_verify);
        if !needs_verify {
            continue;
        }
        close_lemmas(&mut st.val, &analysis.adds, &analysis.subs);
        analysis.deduce_cases(&mut st);
        for inst in insts {
            scratch.check()?;
            if needs_fact_verify(inst) {
                if analysis.verify_inst(bi, &st, inst).is_err() {
                    // Ensure derived facts from recent instructions inside this block are closed.
                    close_lemmas(&mut st.val, &analysis.adds, &analysis.subs);
                    analysis.deduce_cases(&mut st);
                    analysis
                        .verify_inst(bi, &st, inst)
                        .map_err(Error::Invalid)?;
                }
            }
            analysis.step_inst(&mut st, inst);
        }
    }
    Ok(())
}

/// Standalone `wf::facts` check for one body (used by `residue::planner` so
/// specialization never drops a proof or lowers `Element` beyond `wf::facts`).
pub(crate) fn check_body_facts(
    m: &Module,
    sig: &Signature,
    b: &Body,
    recipes: &[RecipeRow],
) -> Result<(), String> {
    let mut ats = Vec::with_capacity(b.addresses.len());
    for (i, a) in b.addresses.iter().enumerate() {
        places::address(m, b, &mut ats, i, a, |_, _, _| {})?;
    }
    let budget = crate::decode::DecodeBudget::built();
    let debit = budget.debit();
    let roots = Roots::new(b, &ats, &debit).map_err(|e| format!("{e:?}"))?;
    check(m, sig, b, &ats, &roots, recipes, &debit).map_err(|e| format!("{e:?}"))
}

/// Inline-array `Step::Element` addresses in `b` whose final element index is
/// proven below the array length by `wf::facts` at every `Inst::Address` site.
pub(crate) fn proven_element_addresses(
    m: &Module,
    sig: &Signature,
    b: &Body,
    recipes: &[RecipeRow],
) -> BTreeSet<AddressId> {
    let mut element_info: Vec<Option<(ValueId, u64)>> = vec![None; b.addresses.len()];
    let mut ats = Vec::with_capacity(b.addresses.len());
    let mut any = false;
    for (i, a) in b.addresses.iter().enumerate() {
        let mut last_elem = None;
        if places::address(m, b, &mut ats, i, a, |idx, len, _| {
            last_elem = Some((idx, len));
        })
        .is_err()
        {
            return BTreeSet::new();
        }
        if let Some(steps) = a.steps.get(&b.pools.steps)
            && matches!(steps.last(), Some(Step::Element(_)))
            && let Some(el) = last_elem
        {
            element_info[i] = Some(el);
            any = true;
        }
    }
    if !any {
        return BTreeSet::new();
    }
    let budget = crate::decode::DecodeBudget::built();
    let debit = budget.debit();
    let Ok(roots) = Roots::new(b, &ats, &debit) else {
        return BTreeSet::new();
    };
    let scratch = debit.scratch();
    let Ok(analysis) = Analysis::new(m, sig, b, &ats, &roots, recipes, &scratch) else {
        return BTreeSet::new();
    };
    let Ok(entry) = solve_entry_states(&analysis, b, &scratch) else {
        return BTreeSet::new();
    };
    let mut proven: BTreeSet<AddressId> = element_info
        .iter()
        .enumerate()
        .filter_map(|(i, e)| e.map(|_| AddressId(i as u32)))
        .collect();
    for (bi, state_opt) in entry.into_iter().enumerate() {
        let Some(mut st) = state_opt else {
            continue;
        };
        let insts = b.blocks[bi].insts.get(&b.insts).unwrap_or_default();
        if !insts
            .iter()
            .any(|i| matches!(i, Inst::Address { address, .. } if proven.contains(address)))
        {
            continue;
        }
        close_lemmas(&mut st.val, &analysis.adds, &analysis.subs);
        for inst in insts {
            if let Inst::Address { address, .. } = *inst
                && proven.contains(&address)
                && let Some((idx, len)) = element_info[address.index()]
            {
                let mut ok = st.val.proves_lt(analysis.term_of(idx), Term::Const(len));
                if !ok {
                    close_lemmas(&mut st.val, &analysis.adds, &analysis.subs);
                    ok = st.val.proves_lt(analysis.term_of(idx), Term::Const(len));
                }
                if !ok {
                    proven.remove(&address);
                }
            }
            analysis.step_inst(&mut st, inst);
        }
    }
    proven
}

fn apply_edge_params(b: &Body, edge: &Edge, st: &mut State) {
    let params = b.blocks[edge.target.index()]
        .params
        .get(&b.pools.values)
        .unwrap_or_default();
    if params.is_empty() {
        return;
    }
    let args = edge.args.get(&b.pools.values).unwrap_or_default();
    let pairs: Vec<(u32, u32)> = args.iter().zip(params).map(|(a, p)| (a.0, p.0)).collect();
    st.val.project_params(&pairs);
    st.mem.project_params(&pairs);
}

fn needs_fact_verify(inst: &Inst) -> bool {
    matches!(
        inst,
        Inst::Address { .. }
            | Inst::Read { .. }
            | Inst::Store { .. }
            | Inst::Copy { .. }
            | Inst::Move { .. }
            | Inst::Carrier { .. }
            | Inst::PutLanes { .. }
            | Inst::Simd {
                op: SimdOp::From | SimdOp::Lanes,
                ..
            }
            | Inst::Drop { .. }
            | Inst::Call { .. }
            | Inst::Pointer { .. }
            | Inst::Case { .. }
            | Inst::SetCase { .. }
            | Inst::Closure { .. }
            | Inst::Grow { .. }
            | Inst::PromoteFrame { .. }
            | Inst::SeqPush { .. }
            | Inst::SeqPop { .. }
            | Inst::SeqTruncate { .. }
            | Inst::Exchange { .. }
            | Inst::Alloc {
                place: AllocPlace::LentFrame(_),
                ..
            }
    )
}
