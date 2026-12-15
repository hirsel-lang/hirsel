pub fn select(
    module: &crate::Module,
    target: impl Into<hirsel_core_layout::BuildTarget>,
) -> std::borrow::Cow<'_, crate::Module> {
    use crate::{Inst, LayoutQuery, Terminator};
    let targeted = |i: &Inst| {
        matches!(
            i,
            Inst::LayoutConst {
                query: LayoutQuery::Target,
                ..
            }
        )
    };
    if !module
        .functions
        .iter()
        .filter_map(|f| f.body.as_ref())
        .any(|b| b.insts.iter().any(targeted))
    {
        return std::borrow::Cow::Borrowed(module);
    }
    let mut module = module.clone();
    let index = target.into().index() as u64;
    for body in module.functions.iter_mut().filter_map(|f| f.body.as_mut()) {
        let mut reads = std::collections::BTreeSet::new();
        for inst in &mut body.insts {
            if let Inst::LayoutConst {
                result,
                query: LayoutQuery::Target,
            } = *inst
            {
                reads.insert(result);
                *inst = Inst::Const {
                    result,
                    bits: index,
                };
            }
        }
        let mut selected = Vec::new();
        for (i, term) in body.terminators.iter_mut().enumerate() {
            if let Terminator::Switch {
                value,
                arms,
                otherwise,
            } = *term
                && reads.contains(&value)
            {
                let arms = arms.get(&body.pools.arms).expect("switch arms are pooled");
                let chosen = arms
                    .iter()
                    .find(|a| a.value == index)
                    .map_or(otherwise, |a| a.edge);
                *term = Terminator::Jump(chosen);
                selected.push(i);
            }
        }
        if !selected.is_empty() {
            fold_selected(body, &selected);
        }
    }
    std::borrow::Cow::Owned(module)
}

/// Splice the selected arm into its predecessor before normal retention.
/// In particular, an absent arm is an empty jump to the continuation. Leaving
/// those jumps in place changes live ranges and spills at development settings.
fn fold_selected(body: &mut crate::Body, selected: &[usize]) {
    use crate::{BlockId, PoolRange, Terminator};
    // Count only reachable predecessors, including unwinds. The discarded
    // arm can still name the continuation until normal retention drops it.
    let mut incoming = vec![0usize; body.blocks.len()];
    incoming[0] = 1;
    let mut pending = vec![0];
    while let Some(i) = pending.pop() {
        crate::ir::for_each_successor(body, i, |target| {
            let count = &mut incoming[target.index()];
            *count += 1;
            if *count == 1 {
                pending.push(target.index());
            }
        });
    }
    let mut chain = Vec::new();
    for &head in selected {
        if incoming[head] == 0 {
            continue;
        }
        chain.clear();
        chain.push(head);
        let mut last = head;
        while let Terminator::Jump(id) = body.terminators[last] {
            let edge = &body.edges[id.index()];
            let next = edge.target.index();
            if edge.cold || incoming[next] != 1 || body.blocks[next].params.len != 0 {
                break;
            }
            chain.push(next);
            incoming[next] = 0;
            last = next;
            if body.blocks[last].insts.len != 0 && selected.binary_search(&last).is_err() {
                break;
            }
        }
        if last == head {
            continue;
        }
        let start = body.insts.len();
        for &i in &chain {
            let r = body.blocks[i].insts;
            let range = r.start as usize..(r.start + r.len) as usize;
            body.insts.extend_from_within(range.clone());
            body.inst_anchors.extend_from_within(range);
        }
        body.blocks[head].insts = PoolRange::new(start as u32, (body.insts.len() - start) as u32);
        body.blocks[head].anchor = body.blocks[last].anchor;
        body.blocks[head].decision = body.blocks[last].decision;
        body.terminators[head] = body.terminators[last].clone();
        if body.parked_returns.remove(&BlockId(last as u32)) {
            body.parked_returns.insert(BlockId(head as u32));
        }
    }
}

pub fn unsupported(module: &crate::Module, function: crate::FuncId) -> Option<String> {
    use crate::{Callee, Inst, Static};
    let body = module.functions[function.index()].body.as_ref()?;
    for block in &body.blocks {
        let start = block.insts.start as usize;
        let insts = block.insts.get(&body.insts)?;
        for (i, inst) in insts.iter().enumerate() {
            let Inst::Call { call } = *inst else { continue };
            let Callee::Direct(f) = body.calls[call.index()].callee else {
                continue;
            };
            let instance = &module.instances[module.functions[f.index()].instance.index()];
            if !instance.definition.is_core("target.unsupported") {
                continue;
            }
            let anchor = body.inst_anchors[start + i];
            let why = insts[..i]
                .iter()
                .zip(&body.inst_anchors[start..start + i])
                .rev()
                .find_map(|(inst, at)| match (inst, *at == anchor) {
                    (Inst::ReadStatic { data, .. }, true) => Some(*data),
                    _ => None,
                })
                .and_then(|data| match &module.statics[data.index()] {
                    Static::Bytes { bytes, .. } => {
                        Some(String::from_utf8_lossy(bytes).into_owned())
                    }
                    Static::Aggregate { .. }
                    | Static::Computed { .. }
                    | Static::DataWitness { .. } => None,
                });
            return Some(why.unwrap_or_default());
        }
    }
    None
}
