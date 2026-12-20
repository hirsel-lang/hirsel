use super::*;

mod bulk;
mod repeat;

mod scopes;

#[cfg(test)]
pub fn module(m: &Module) -> R {
    module_with_budget(m, &crate::decode::DecodeBudget::built().debit()).map_err(|e| e.to_string())
}

pub fn metering_with_budget(m: &Module, budget: &Debit<'_>) -> Result<(), Error> {
    #[cfg(test)]
    super::guard_kill::record(m);
    structural(m, budget)?;
    for f in &m.functions {
        if let Some(b) = &f.body {
            for call in &b.calls {
                budget.check()?;
                if matches!(
                    call.callee,
                    Callee::Runtime(RtOp::StepRoom | RtOp::StepPaid)
                ) {
                    return Err(Error::Invalid(
                        "step window operation in canonical CoreIR".into(),
                    ));
                }
            }
        }
    }
    check(m, budget)
}

fn check(module: &Module, budget: &Debit<'_>) -> Result<(), Error> {
    let scratch = budget.scratch();
    let mut entries = Vec::new();
    scratch.reserve(&mut entries, module.functions.len())?;
    let mut nodes = 0usize;
    for function in &module.functions {
        scratch.check()?;
        entries.push(nodes);
        if let Some(body) = &function.body {
            nodes = nodes
                .checked_add(body.blocks.len())
                .ok_or_else(|| Error::Limit(scratch.bytes_overflow()))?;
        }
    }
    let external = nodes;
    let size = nodes
        .checked_add(1)
        .ok_or_else(|| Error::Limit(scratch.bytes_overflow()))?;
    let mut edges = Vec::<Vec<usize>>::new();
    scratch.reserve(&mut edges, size)?;
    edges.resize_with(size, Vec::new);
    let mut incoming = Vec::new();
    scratch.reserve(&mut incoming, size)?;
    incoming.resize(size, 0usize);
    let mut connect = |from: usize, to: usize| -> Result<(), Error> {
        scratch.reserve(&mut edges[from], 1)?;
        edges[from].push(to);
        incoming[to] += 1;
        Ok(())
    };
    let mut layouts = repeat::Layouts::new(&scratch);
    for (fi, function) in module.functions.iter().enumerate() {
        let Some(body) = &function.body else { continue };
        let local = scratch.scratch();
        scopes::check(module, body, &local)?;
        let facts = bulk::Facts::new(body, &local)?;
        let paid = repeat::paid_repeats(module, body, &facts, &mut layouts, &local)?;
        facts.check_operations(body, &local)?;
        let entry = entries[fi];
        connect(external, entry)?;
        'blocks: for (bi, block) in body.blocks.iter().enumerate() {
            scratch.check()?;
            let node = entry + bi;
            for inst in block.insts.get(&body.insts).unwrap_or_default() {
                scratch.check()?;
                if let Some(fail) = inst.fail(body) {
                    connect(node, entry + fail.index())?;
                }
                if let Inst::Call { call } = *inst
                    && let Callee::Direct(f) = body.calls[call.index()].callee
                    && module.functions[f.index()].body.is_some()
                {
                    connect(node, entries[f.index()])?;
                }
                if !matches!(
                    inst,
                    Inst::Const { .. }
                        | Inst::Unary { .. }
                        | Inst::Binary { .. }
                        | Inst::IntArith { .. }
                        | Inst::Compare { .. }
                        | Inst::Convert { .. }
                        | Inst::LoopIteration
                        | Inst::StackCheck { .. }
                        | Inst::BuiltinUse { .. }
                ) {
                    continue 'blocks;
                }
            }
            if paid[bi] {
                continue;
            }
            let mut edge =
                |id: EdgeId| connect(node, entry + body.edges[id.index()].target.index());
            match body.terminators[bi] {
                Terminator::Jump(e) => edge(e)?,
                Terminator::Branch { yes, no, .. } => {
                    edge(yes)?;
                    edge(no)?;
                }
                Terminator::Switch {
                    arms, otherwise, ..
                } => {
                    for arm in arms.get(&body.pools.arms).unwrap_or_default() {
                        edge(arm.edge)?;
                    }
                    edge(otherwise)?;
                }
                Terminator::Raise {
                    cleanup: Some(fail),
                    ..
                } => connect(node, entry + fail.index())?,
                _ => {}
            }
        }
    }
    let mut pending = Vec::new();
    scratch.reserve(&mut pending, size)?;
    for (i, &n) in incoming.iter().enumerate() {
        scratch.check()?;
        if n == 0 {
            pending.push(i);
        }
    }
    let mut removed = 0;
    while let Some(i) = pending.pop() {
        scratch.check()?;
        removed += 1;
        for &next in &edges[i] {
            scratch.check()?;
            incoming[next] -= 1;
            if incoming[next] == 0 {
                pending.push(next);
            }
        }
    }
    if removed == size {
        return Ok(());
    }
    let left = incoming.iter().position(|&n| n != 0).unwrap_or(external);
    let at = entries
        .iter()
        .rposition(|&e| e <= left && left < external)
        .map_or_else(String::new, |f| format!("f{f} b{}: ", left - entries[f]));
    Err(Error::Invalid(format!(
        "{at}control-flow or call cycle without a metering charge"
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode::{DecodeBudget, DecodeLimit, DecodeLimits};

    #[test]
    fn graph_storage_is_charged_to_the_callers_debit() {
        let module = crate::text::parse(include_str!("../../samples/control.core")).unwrap();
        let budget = DecodeBudget::new(DecodeLimits {
            bytes: 1,
            members: usize::MAX,
            slots: usize::MAX,
            depth: usize::MAX,
            deadline: None,
        });
        assert!(matches!(
            check(&module, &budget.debit()),
            Err(Error::Limit(DecodeLimit::Bytes { limit: 1, .. }))
        ));
        check(&module, &DecodeBudget::fixture().debit()).unwrap();
    }
}
