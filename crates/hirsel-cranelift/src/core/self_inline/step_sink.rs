use super::*;
use hirsel_core_layout::storage::zeroed_slot;

pub(super) fn collapse_empty_jumps(body: &mut Body) {
    let n = body.blocks.len();
    let mut forward: Vec<Option<BlockId>> = vec![None; n];
    for b in 1..n {
        if body.blocks[b].decision
            || body.blocks[b].insts.len != 0
            || body.blocks[b].params.len != 0
        {
            continue;
        }
        if let Terminator::Jump(edge_id) = body.terminators[b] {
            let edge = &body.edges[edge_id.index()];
            if edge.args.len == 0 && edge.target.index() != b {
                forward[b] = Some(edge.target);
            }
        }
    }
    if !forward.iter().any(Option::is_some) {
        return;
    }
    let resolve = |mut target: BlockId| -> BlockId {
        for _ in 0..n {
            if let Some(next) = forward[target.index()] {
                target = next;
            } else {
                break;
            }
        }
        target
    };
    for edge in &mut body.edges {
        if edge.args.len == 0 {
            edge.target = resolve(edge.target);
        }
    }
    for inst in &mut body.insts {
        match inst {
            Inst::Unary { fail, .. }
            | Inst::Binary { fail, .. }
            | Inst::Address { fail, .. }
            | Inst::Step { fail }
            | Inst::StackCheck { fail }
            | Inst::Simd { fail, .. }
            | Inst::Drop { fail, .. }
            | Inst::SeqTruncate { fail, .. } => {
                if let Some(target) = fail {
                    *target = resolve(*target);
                }
            }
            _ => {}
        }
    }
    for call in &mut body.calls {
        if let Some(target) = &mut call.fail {
            *target = resolve(*target);
        }
    }
    for term in &mut body.terminators {
        if let Terminator::Raise {
            cleanup: Some(target),
            ..
        } = term
        {
            *target = resolve(*target);
        }
    }
    for (b, fwd) in forward.iter().enumerate() {
        if fwd.is_some() {
            body.terminators[b] = Terminator::Unreachable;
        }
    }
}

fn is_pure_before_branch(types: &[hirsel_core_layout::Row], body: &Body, inst: &Inst) -> bool {
    match *inst {
        Inst::Const { .. }
        | Inst::Compare { .. }
        | Inst::Unary {
            op: UnaryOp::Not | UnaryOp::BitNot,
            ..
        }
        | Inst::BuiltinUse { .. } => true,
        Inst::StorageLive { slot } => match body.slots[slot.index()] {
            PlaceTy::Value(_) => true,
            PlaceTy::Declared(t) => !zeroed_slot(
                types,
                &hirsel_core_layout::FieldTy::Inline(hirsel_core_layout::TypeRef(t.0)),
            ),
        },
        Inst::Address {
            address,
            fail: None,
        } => {
            let a = &body.addresses[address.index()];
            matches!(a.base, AddressBase::Slot(_) | AddressBase::Address(_))
                && !a
                    .steps
                    .get(&body.pools.steps)
                    .unwrap()
                    .iter()
                    .any(|s| matches!(s, Step::Deref | Step::Element(_)))
        }
        _ => false,
    }
}

fn reaches_matching_step(
    types: &[hirsel_core_layout::Row],
    body: &Body,
    block_insts: &[Vec<(Inst, Option<Anchor>)>],
    preds: &[usize],
    b: usize,
    fail: Option<BlockId>,
    depth: usize,
) -> bool {
    let mut only_pure_before_branch = true;
    for (inst, _) in &block_insts[b] {
        match *inst {
            Inst::Step { fail: next } => return next == fail,
            _ if is_pure_before_branch(types, body, inst) => {}
            Inst::Convert { .. }
            | Inst::IntArith { .. }
            | Inst::Binary {
                op: BinaryOp::Add | BinaryOp::Sub,
                ..
            } => {
                only_pure_before_branch = false;
            }
            _ => return false,
        }
    }
    if depth == 0 || !only_pure_before_branch {
        return false;
    }
    if let Terminator::Branch { yes, no, .. } = body.terminators[b] {
        let yt = body.edges[yes.index()].target.index();
        let nt = body.edges[no.index()].target.index();
        if yt != nt && preds[yt] == 1 && preds[nt] == 1 {
            return reaches_matching_step(types, body, block_insts, preds, yt, fail, depth - 1)
                || reaches_matching_step(types, body, block_insts, preds, nt, fail, depth - 1);
        }
    }
    false
}

pub(super) fn sink_branch_steps(types: &[hirsel_core_layout::Row], body: &mut Body) {
    let n = body.blocks.len();
    let mut preds = vec![0usize; n];
    for b in 0..n {
        let start = body.blocks[b].insts.start as usize;
        let end = start + body.blocks[b].insts.len as usize;
        for inst in &body.insts[start..end] {
            if let Some(fail) = inst.fail(body) {
                preds[fail.index()] += 1;
            }
        }
        match &body.terminators[b] {
            Terminator::Jump(e) => preds[body.edges[e.index()].target.index()] += 1,
            Terminator::Branch { yes, no, .. } => {
                preds[body.edges[yes.index()].target.index()] += 1;
                preds[body.edges[no.index()].target.index()] += 1;
            }
            Terminator::Switch {
                arms, otherwise, ..
            } => {
                preds[body.edges[otherwise.index()].target.index()] += 1;
                for arm in arms.get(&body.pools.arms).unwrap() {
                    preds[body.edges[arm.edge.index()].target.index()] += 1;
                }
            }
            Terminator::Raise {
                cleanup: Some(target),
                ..
            } => preds[target.index()] += 1,
            _ => {}
        }
    }

    let mut block_insts: Vec<Vec<(Inst, Option<Anchor>)>> = body
        .blocks
        .iter()
        .map(|b| {
            let start = b.insts.start as usize;
            let end = start + b.insts.len as usize;
            (start..end)
                .map(|i| {
                    (
                        body.insts[i].clone(),
                        body.inst_anchors.get(i).copied().flatten(),
                    )
                })
                .collect()
        })
        .collect();

    let mut any_changed = false;
    for _ in 0..2 {
        let mut changed = false;
        for b in 0..n {
            let Terminator::Branch { yes, no, .. } = body.terminators[b] else {
                continue;
            };
            let yt = body.edges[yes.index()].target.index();
            let nt = body.edges[no.index()].target.index();
            if yt == nt || preds[yt] != 1 || preds[nt] != 1 {
                continue;
            }
            let rows = &block_insts[b];
            let mut step_pos = None;
            for idx in (0..rows.len()).rev() {
                if matches!(rows[idx].0, Inst::Step { .. }) {
                    step_pos = Some(idx);
                    break;
                }
                if !is_pure_before_branch(types, body, &rows[idx].0) {
                    break;
                }
            }
            let Some(pos) = step_pos else {
                continue;
            };
            let Inst::Step { fail } = rows[pos].0 else {
                unreachable!("step_pos was recorded only for Inst::Step")
            };
            let mut has_earlier_step_in_run = false;
            for (inst, _) in rows[..pos].iter().rev() {
                match *inst {
                    Inst::Step { fail: prev } => {
                        has_earlier_step_in_run = prev == fail;
                        break;
                    }
                    _ if is_pure_before_branch(types, body, inst)
                        || matches!(
                            inst,
                            Inst::Binary {
                                op: BinaryOp::Add | BinaryOp::Sub,
                                ..
                            } | Inst::Convert { .. }
                                | Inst::IntArith { .. }
                        ) => {}
                    _ => break,
                }
            }
            if has_earlier_step_in_run {
                continue;
            }
            if !reaches_matching_step(types, body, &block_insts, &preds, yt, fail, 1)
                && !reaches_matching_step(types, body, &block_insts, &preds, nt, fail, 1)
            {
                continue;
            }
            let step_row = block_insts[b].remove(pos);
            block_insts[yt].insert(0, step_row.clone());
            block_insts[nt].insert(0, step_row);
            changed = true;
            any_changed = true;
        }
        if !changed {
            break;
        }
    }

    if any_changed {
        let keep_anchors = !body.inst_anchors.is_empty();
        repack_insts(body, block_insts, keep_anchors);
    }
}
