use super::*;

/// Blocks entered only through edges the front marked cold (core-ir Edge::cold)
/// or from blocks that are cold themselves; Cranelift lays them out last.
pub(super) fn cold_blocks(body: &Body) -> Vec<bool> {
    let n = body.blocks.len();
    let mut incoming: Vec<Vec<(usize, bool)>> = vec![Vec::new(); n];
    for b in 0..n {
        let mut edges = Vec::new();
        match &body.terminators[b] {
            Terminator::Jump(e) => edges.push(*e),
            Terminator::Branch { yes, no, .. } => edges.extend([*yes, *no]),
            Terminator::Switch {
                arms, otherwise, ..
            } => {
                edges.push(*otherwise);
                edges.extend(
                    arms.get(&body.pools.arms)
                        .unwrap()
                        .iter()
                        .map(|arm| arm.edge),
                );
            }
            Terminator::Raise {
                cleanup: Some(block),
                ..
            } => incoming[block.index()].push((b, false)),
            _ => {}
        }
        for e in edges {
            let e = &body.edges[e.index()];
            incoming[e.target.index()].push((b, e.cold));
        }
        for inst in body.blocks[b].insts.get(&body.insts).unwrap() {
            if let Some(block) = inst.fail(body) {
                incoming[block.index()].push((b, false));
            }
        }
    }
    let mut cold = vec![false; n];
    loop {
        let mut changed = false;
        for b in 1..n {
            if !cold[b]
                && !incoming[b].is_empty()
                && incoming[b].iter().all(|&(from, edge)| edge || cold[from])
            {
                cold[b] = true;
                changed = true;
            }
        }
        if !changed {
            return cold;
        }
    }
}

// A producer's block numbers need not be topological. Reverse postorder makes
// dominating definitions available before their uses; loop parameters already
// have their Cranelift values before any instruction is lowered.
pub(super) fn order(body: &Body) -> (Vec<usize>, bool) {
    let mut result = Vec::with_capacity(body.blocks.len());
    let acyclic = walk(body, |block| result.push(block));
    result.reverse();
    (result, !acyclic)
}

// A context saved in the body stays live across every loop iteration.
// Keep the save in the caller's wrapper when there is a cycle.
pub(super) fn acyclic(body: &Body) -> bool {
    walk(body, |_| {})
}

fn walk(body: &Body, mut finish: impl FnMut(usize)) -> bool {
    #[derive(Clone, Copy)]
    enum State {
        New,
        Active,
        Done,
    }
    let mut seen = vec![State::New; body.blocks.len()];
    let mut acyclic = true;
    let mut pending = vec![(0usize, false)];
    while let Some((b, exit)) = pending.pop() {
        if exit {
            seen[b] = State::Done;
            finish(b);
            continue;
        }
        match seen[b] {
            State::New => seen[b] = State::Active,
            State::Active => {
                acyclic = false;
                continue;
            }
            State::Done => continue,
        }
        pending.push((b, true));
        let mut target = |block: BlockId| pending.push((block.index(), false));
        let mut edge = |e: EdgeId| target(body.edges[e.index()].target);
        match &body.terminators[b] {
            Terminator::Jump(e) => edge(*e),
            Terminator::Branch { yes, no, .. } => {
                edge(*no);
                edge(*yes);
            }
            Terminator::Switch {
                arms, otherwise, ..
            } => {
                edge(*otherwise);
                for arm in arms.get(&body.pools.arms).unwrap() {
                    edge(arm.edge);
                }
            }
            Terminator::Raise {
                cleanup: Some(block),
                ..
            } => target(*block),
            _ => {}
        }
        for inst in body.blocks[b].insts.get(&body.insts).unwrap() {
            if let Some(block) = inst.fail(body) {
                target(block);
            }
        }
    }
    acyclic
}
