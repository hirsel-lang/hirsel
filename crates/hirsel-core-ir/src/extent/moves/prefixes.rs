use super::*;
use hirsel_core_layout::{FieldTy, Fixed, TypeRef, case_word, storage::zeroed_slot};

fn fixed(recipes: &[RecipeRow], ty: PlaceTy) -> Option<&Fixed> {
    let PlaceTy::Declared(t) = ty else {
        return None;
    };
    match &recipes[t.index()].layout {
        Layout::Fixed(f) => Some(f),
        Layout::Compact(_) => None,
    }
}

pub(super) fn forward_empty(
    m: &Module,
    recipes: &[RecipeRow],
    sig: &Signature,
    b: &Body,
) -> Option<Body> {
    let empty = |address: AddressId, case| {
        let ty = b.addresses[address.index()].ty;
        let PlaceTy::Declared(t) = ty else {
            return false;
        };
        fixed_size(m, recipes, ty).is_some_and(|size| size > MOVE_BYTES)
            && m.types[t.index()]
                .fields(Some(case))
                .is_some_and(<[_]>::is_empty)
    };
    if !b
        .insts
        .iter()
        .any(|i| matches!(*i, Inst::SetCase {address,case} if empty(address,case)))
    {
        return None;
    }
    let params = b.blocks.first()?.params.get(&b.pools.values)?;
    let outputs: Vec<_> = params
        .iter()
        .skip(usize::from(sig.dest.is_some()))
        .zip(&sig.params)
        .filter_map(|(&v, p)| match *p {
            Param::Address {
                place: PlaceTy::Declared(t),
                loan: Loan::Mut,
            } => Some((v, t, 0)),
            _ => None,
        })
        .collect();
    if outputs.is_empty() || !predecessors(b)[0].is_empty() {
        return None;
    }
    let roots = roots(b, &outputs);
    let formals: Vec<_> = outputs.iter().map(|t| t.0).collect();
    let from = provenance_with_formals(b, &m.signatures, &formals);
    let k = b.slots.len();
    let private = private_slots(m, b, &roots, &from, k + outputs.len());
    let mut out = None;
    let mut tags = HashMap::new();
    for block in &b.blocks {
        tags.clear();
        for (j, inst) in block.insts.get(&b.insts)?.iter().enumerate() {
            if let Inst::Copy {
                to,
                from: src,
                len: CopyLen::Whole,
                transfer: Transfer::Move,
            } = *inst
                && let (Some(a), Some(d)) = (&roots[src.index()], &roots[to.index()])
                && a.exact
                && a.path.is_empty()
                && a.slot < k
                && d.exact
                && d.slot >= k
                && row_at(m, PlaceTy::Declared(outputs[d.slot - k].1), &d.path)
                    .map(PlaceTy::Declared)
                    == Some(b.slots[a.slot])
                && b.slots[a.slot] == b.addresses[src.index()].ty
                && b.slots[a.slot] == b.addresses[to.index()].ty
                && let Some(&case) = tags.get(&a.slot)
            {
                out.get_or_insert_with(|| b.clone()).insts[block.insts.start as usize + j] =
                    Inst::SetCase { address: to, case };
            }
            match *inst {
                Inst::Pointer { .. } | Inst::Address { .. } => {}
                Inst::StorageLive { slot } | Inst::StorageDead { slot } => {
                    tags.remove(&slot.index());
                }
                _ => visit_operands(
                    b,
                    inst,
                    |name| {
                        for &s in &from[name] {
                            tags.remove(&(s as usize));
                        }
                    },
                    |_| {},
                ),
            }
            if let Inst::SetCase { address, case } = *inst
                && let Some(r) = &roots[address.index()]
                && r.exact
                && r.path.is_empty()
                && r.slot < k
                && private[r.slot]
                && b.slots[r.slot] == b.addresses[address.index()].ty
                && empty(address, case)
            {
                tags.insert(r.slot, case);
            }
        }
    }
    out
}

fn offset(layout: &Fixed, path: &[Step]) -> u64 {
    match path.first() {
        Some(Step::Field(f)) => layout.offsets[0][*f as usize],
        Some(Step::CaseField { case, field }) => layout.offsets[*case as usize][*field as usize],
        _ => 0,
    }
}

impl ReturnSlots {
    // Keep distinct typed places for projections, tag reads and cleanup. Only the
    // stack allocation is shared, so the two layouts need not have the same type.
    pub fn coalesce_moves(
        &mut self,
        m: &Module,
        recipes: &[RecipeRow],
        b: &Body,
        constants: &[Option<u64>],
    ) {
        if !b.slots.iter().any(|&ty| {
            fixed_size(m, recipes, ty).is_some_and(|size| size > hirsel_core_layout::SEQ_CARRIER)
        }) || b.slots.len() < 2
            || !b.insts.iter().any(|i| {
                matches!(
                    i,
                    Inst::Copy {
                        len: CopyLen::Whole,
                        transfer: Transfer::Move,
                        ..
                    }
                )
            })
        {
            return;
        }
        let roots = roots(b, &[]);
        let layout = |s: usize| fixed(recipes, b.slots[s]).unwrap();
        let prefix = |x: AddressId| {
            let r = roots[x.index()].as_ref()?;
            let ty = b.slots[r.slot];
            (r.exact
                && r.path.len() <= 1
                && self.slots.get(r.slot) != Some(&true)
                && fixed_size(m, recipes, ty)? > hirsel_core_layout::SEQ_CARRIER
                && row_at(m, ty, &r.path).map(PlaceTy::Declared) == Some(b.addresses[x.index()].ty)
                && offset(layout(r.slot), &r.path) == 0)
                .then_some(r.slot)
        };
        let mut moves = Vec::new();
        for (i, inst) in b.insts.iter().enumerate() {
            if let Inst::Copy {
                to,
                from,
                len: CopyLen::Whole,
                transfer: Transfer::Move,
            } = *inst
                && let (Some(dst), Some(src)) = (prefix(to), prefix(from))
                && src != dst
                && b.addresses[to.index()].ty == b.addresses[from.index()].ty
                && fixed_size(m, recipes, b.addresses[to.index()].ty)
                    == Some(layout(src).size.min(layout(dst).size))
            {
                moves.push((i, src, dst));
            }
        }
        if moves.is_empty() {
            return;
        }
        let k = b.slots.len();
        let from = provenance(b, &m.signatures);
        let private = private_slots(m, b, &roots, &from, k);
        moves.retain(|&(_, a, b)| private[a] && private[b]);
        if moves.is_empty() {
            return;
        }
        let f = flow(b);
        let mut group: Vec<usize> = (0..k).collect();
        let mut member = vec![false; k];
        let mut copies = vec![false; b.insts.len()];
        for &(i, a, b) in &moves {
            member[a] = true;
            member[b] = true;
            copies[i] = true;
            let (mut home, mut other) = (group[a], group[b]);
            if home == other {
                continue;
            }
            if layout(home).size < layout(other).size {
                std::mem::swap(&mut home, &mut other);
            }
            for g in &mut group {
                if *g == other {
                    *g = home;
                }
            }
        }
        let mut uses = accesses(m, recipes, b, &f, &roots, &from, &member, constants);
        let mut transfer = vec![false; f.points];
        let mut starts = vec![vec![]; k];
        for (bi, block) in b.blocks.iter().enumerate() {
            for (j, inst) in block.insts.get(&b.insts).unwrap().iter().enumerate() {
                let p = f.base[bi] + j;
                let index = block.insts.start as usize + j;
                if let Inst::StorageLive { slot } = *inst
                    && member[slot.index()]
                {
                    starts[slot.index()].push((index, p));
                }
                transfer[p] = copies[index];
                if transfer[p]
                    && let Inst::Copy { to, .. } = *inst
                {
                    for a in &mut uses[p] {
                        if a.kill
                            && fixed_size(m, recipes, b.addresses[to.index()].ty)
                                == Some(layout(a.slot).size)
                        {
                            a.path.clear();
                        }
                    }
                }
                if let Inst::SetCase { address, case } = *inst
                    && let Some(tag) =
                        fixed(recipes, b.addresses[address.index()].ty).and_then(|l| l.tag)
                    && case_word(&tag, case).is_none()
                {
                    uses[p].clear();
                }
            }
        }
        // An inline array of pointers needs its initial nulls until a complete
        // overwrite on every path. A retained clear interferes like any store.
        let mut omit = moves
            .into_iter()
            .map(|(i, s, _)| (i, s))
            .collect::<Vec<_>>();
        for (s, starts) in starts.iter().enumerate() {
            if starts.is_empty() {
                continue;
            }
            let PlaceTy::Declared(t) = b.slots[s] else {
                continue;
            };
            let zero = zeroed_slot(&m.types, &FieldTy::Inline(TypeRef(t.0)));
            let needed = zero.then(|| {
                let mut fields = m.types[t.index()]
                    .fields(None)
                    .unwrap_or_default()
                    .iter()
                    .enumerate()
                    .filter(|(_, field)| zeroed_slot(&m.types, &field.ty));
                let only = match (fields.next(), fields.next()) {
                    (Some((i, _)), None) => Some(Step::Field(i as u32)),
                    _ => None,
                };
                needed_after(&f, &uses, s, only.as_slice())
            });
            for &(i, p) in starts {
                let clear = needed.as_ref().is_some_and(|n| n[p]);
                uses[p][0].write = clear;
                if zero && !clear {
                    omit.push((i, s));
                }
            }
        }
        let mut blocked = vec![false; k];
        for s in 0..k {
            let home = group[s];
            if !member[s] || blocked[home] {
                continue;
            }
            if layout(s).align > layout(home).align {
                blocked[home] = true;
                continue;
            }
            let needed = needed_after(&f, &uses, s, &[]);
            for (p, at) in uses.iter().enumerate() {
                let here = at.iter().any(|a| a.slot == s && !a.begin);
                if at.iter().any(|a| {
                    a.slot != s
                        && group[a.slot] == home
                        && (here && !transfer[p]
                            || a.write
                                && needed[p]
                                && offset(layout(a.slot), &a.path) < layout(s).size)
                }) {
                    blocked[home] = true;
                    break;
                }
            }
        }
        for (i, src) in omit {
            if !blocked[group[src]] {
                self.omitted.resize(b.insts.len(), false);
                self.omitted[i] = true;
            }
        }
        self.homes = (0..k)
            .map(|s| (member[s] && !blocked[group[s]]).then_some(group[s]))
            .collect();
    }
}
