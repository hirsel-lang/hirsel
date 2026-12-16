use super::*;
use std::borrow::Cow;
use std::collections::HashSet;

mod step_sink;

const MAX_SEMANTIC_INSTS: usize = 48;
const MAX_TOTAL_INSTS: usize = 128;
const MAX_BLOCKS: usize = 16;
const MAX_SELF_CALLS: usize = 4;
const MAX_FRAME_BYTES: u64 = 256;

pub(super) fn inline_self_calls<'a>(
    mut module: Cow<'a, c::Module>,
    layouts: &[hirsel_core_layout::RecipeRow],
) -> Cow<'a, c::Module> {
    let candidates: Vec<usize> = module
        .functions
        .iter()
        .enumerate()
        .filter_map(|(i, f)| {
            let body = f.body.as_ref()?;
            eligible(&module, layouts, FuncId(i as u32), f, body).then_some(i)
        })
        .collect();
    if candidates.is_empty() {
        return module;
    }
    let m = module.to_mut();
    for i in candidates {
        let sig = m.signatures[m.functions[i].signature.index()].clone();
        let types = &m.types;
        let body = m.functions[i].body.as_mut().unwrap();
        inline_one_level(FuncId(i as u32), &sig, body);
        step_sink::collapse_empty_jumps(body);
        step_sink::sink_branch_steps(types, body);
    }
    module
}

fn eligible(
    module: &c::Module,
    layouts: &[hirsel_core_layout::RecipeRow],
    func_id: FuncId,
    f: &c::Function,
    body: &Body,
) -> bool {
    if f.pack_export
        || f.cold
        || !body.parked_returns.is_empty()
        || !body.callable_parameters.is_empty()
        || !body.compact_roots.is_empty()
        || !body.frame_obligations().is_empty()
        || body.blocks.is_empty()
        || body.blocks.len() > MAX_BLOCKS
        || body.insts.len() > MAX_TOTAL_INSTS
        || body.edges.iter().any(|e| e.target.0 == 0)
        || c::native_frame_bytes(body, &module.types, layouts) > MAX_FRAME_BYTES
    {
        return false;
    }
    let semantic_insts = body
        .insts
        .iter()
        .filter(|inst| {
            !matches!(
                inst,
                Inst::Address { .. }
                    | Inst::StorageLive { .. }
                    | Inst::StorageDead { .. }
                    | Inst::Pointer { .. }
            )
        })
        .count();
    if semantic_insts > MAX_SEMANTIC_INSTS {
        return false;
    }
    for &slot in &body.slots {
        if let PlaceTy::Declared(t) = slot
            && layouts.get(t.index()).is_some_and(|row| row.drop.is_some())
        {
            return false;
        }
    }
    let sig = &module.signatures[f.signature.index()];
    let b0_insts = body.blocks[0].insts;
    let b0_end = b0_insts.start as usize + b0_insts.len as usize;
    let mut self_calls = 0usize;
    let mut has_addr_self_arg = vec![false; body.blocks[0].params.len as usize];
    for (idx, inst) in body.insts.iter().enumerate() {
        match *inst {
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
            | Inst::Address { .. }
            | Inst::Read { .. }
            | Inst::Store { .. }
            | Inst::StorageLive { .. }
            | Inst::StorageDead { .. }
            | Inst::UpdateMask { .. }
            | Inst::Pointer { .. }
            | Inst::Copy { .. }
            | Inst::Move { .. }
            | Inst::Case { .. }
            | Inst::SetCase { .. }
            | Inst::Step { .. }
            | Inst::LayoutConst { .. }
            | Inst::CompactWidth { .. }
            | Inst::Simd { .. }
            | Inst::SimdTernary { .. }
            | Inst::SimdShuffle { .. }
            | Inst::SimdExtract { .. }
            | Inst::PutLanes { .. }
            | Inst::BuiltinUse { .. }
            | Inst::LoopIteration
            | Inst::Prefetch { .. } => {}
            Inst::StackCheck { fail } => {
                if fail.is_some() || idx < b0_insts.start as usize || idx >= b0_end {
                    return false;
                }
            }
            Inst::Call { call } => {
                let site = &body.calls[call.index()];
                match site.callee {
                    Callee::Direct(callee) if callee == func_id => {
                        if site.fail.is_some() || site.signature != f.signature {
                            return false;
                        }
                        self_calls += 1;
                        let args = site.args.get(&body.pools.args).unwrap();
                        if args.len() != has_addr_self_arg.len() {
                            return false;
                        }
                        for (k, arg) in args.iter().enumerate() {
                            if matches!(arg, Arg::Address(_)) {
                                has_addr_self_arg[k] = true;
                            }
                        }
                    }
                    Callee::Direct(_) => {}
                    _ => return false,
                }
            }
            _ => return false,
        }
    }
    if !(1..=MAX_SELF_CALLS).contains(&self_calls) {
        return false;
    }
    let b0_params = body.blocks[0].params.get(&body.pools.values).unwrap();
    if b0_params.len() != usize::from(sig.dest.is_some()) + sig.params.len() {
        return false;
    }
    for (k, &is_addr) in has_addr_self_arg.iter().enumerate() {
        if !is_addr {
            continue;
        }
        let param = b0_params[k];
        for a in &body.addresses {
            for &step in a.steps.get(&body.pools.steps).unwrap() {
                if matches!(step, Step::Byte(v) | Step::Index(v) | Step::Element(v) if v == param) {
                    return false;
                }
            }
        }
        for inst in &body.insts {
            if matches!(inst, Inst::Address { .. }) {
                continue;
            }
            if c::extent::operands(body, inst).0.contains(&param.index()) {
                return false;
            }
        }
        for block in 0..body.blocks.len() {
            if c::extent::terminator_uses(body, block).contains(&param.index()) {
                return false;
            }
        }
    }
    true
}

fn map_val(v: ValueId, val_map: &[Option<ValueId>]) -> ValueId {
    val_map[v.index()].expect("mapped value")
}

fn map_addr(a: AddressId, addr_map: &[AddressId]) -> AddressId {
    addr_map[a.index()]
}

fn map_block(b: BlockId, block_map: &[BlockId]) -> BlockId {
    block_map[b.index()]
}

fn map_opt_block(b: Option<BlockId>, block_map: &[BlockId]) -> Option<BlockId> {
    b.map(|id| map_block(id, block_map))
}

fn map_copy_len(len: CopyLen, val_map: &[Option<ValueId>]) -> CopyLen {
    match len {
        CopyLen::Whole => CopyLen::Whole,
        CopyLen::Elements(v) => CopyLen::Elements(map_val(v, val_map)),
        CopyLen::Bytes(v) => CopyLen::Bytes(map_val(v, val_map)),
    }
}

fn remap_inst(
    inst: &Inst,
    val_map: &[Option<ValueId>],
    slot_map: &[SlotId],
    addr_map: &[AddressId],
    block_map: &[BlockId],
    call_map: &[CallId],
) -> Inst {
    let mv = |v| map_val(v, val_map);
    let ma = |a| map_addr(a, addr_map);
    let mb = |b| map_opt_block(b, block_map);
    match inst.clone() {
        Inst::Const { result, bits } => Inst::Const {
            result: mv(result),
            bits,
        },
        Inst::ReadStatic { result, data } => Inst::ReadStatic {
            result: mv(result),
            data,
        },
        Inst::FunctionRef { result, function } => Inst::FunctionRef {
            result: mv(result),
            function,
        },
        Inst::DescriptorRef {
            result,
            function,
            identity,
            spawn,
        } => Inst::DescriptorRef {
            result: mv(result),
            function,
            identity,
            spawn,
        },
        Inst::Unary {
            result,
            op,
            operand,
            fail,
        } => Inst::Unary {
            result: mv(result),
            op,
            operand: mv(operand),
            fail: mb(fail),
        },
        Inst::Binary {
            result,
            op,
            left,
            right,
            fail,
        } => Inst::Binary {
            result: mv(result),
            op,
            left: mv(left),
            right: mv(right),
            fail: mb(fail),
        },
        Inst::Compare {
            result,
            op,
            left,
            right,
        } => Inst::Compare {
            result: mv(result),
            op,
            left: mv(left),
            right: mv(right),
        },
        Inst::Convert {
            result,
            flag,
            operand,
            mode,
        } => Inst::Convert {
            result: mv(result),
            flag: flag.map(mv),
            operand: mv(operand),
            mode,
        },
        Inst::IntArith {
            result,
            flag,
            op,
            mode,
            left,
            right,
        } => Inst::IntArith {
            result: mv(result),
            flag: flag.map(mv),
            op,
            mode,
            left: mv(left),
            right: mv(right),
        },
        Inst::MulAdd {
            result,
            left,
            right,
            addend,
        } => Inst::MulAdd {
            result: mv(result),
            left: mv(left),
            right: mv(right),
            addend: mv(addend),
        },
        Inst::ScalarUnary {
            result,
            op,
            operand,
        } => Inst::ScalarUnary {
            result: mv(result),
            op,
            operand: mv(operand),
        },
        Inst::Address { address, fail } => Inst::Address {
            address: ma(address),
            fail: mb(fail),
        },
        Inst::Read {
            result,
            address,
            mode,
        } => Inst::Read {
            result: mv(result),
            address: ma(address),
            mode,
        },
        Inst::Store { address, value } => Inst::Store {
            address: ma(address),
            value: mv(value),
        },
        Inst::StorageLive { slot } => Inst::StorageLive {
            slot: slot_map[slot.index()],
        },
        Inst::StorageDead { slot } => Inst::StorageDead {
            slot: slot_map[slot.index()],
        },
        Inst::UpdateMask {
            result,
            mask,
            field,
            initialized,
        } => Inst::UpdateMask {
            result: mv(result),
            mask: mv(mask),
            field,
            initialized,
        },
        Inst::Call { call } => Inst::Call {
            call: call_map[call.index()],
        },
        Inst::Pointer { result, address } => Inst::Pointer {
            result: mv(result),
            address: ma(address),
        },
        Inst::Copy {
            to,
            from,
            len,
            transfer,
        } => Inst::Copy {
            to: ma(to),
            from: ma(from),
            len: map_copy_len(len, val_map),
            transfer,
        },
        Inst::Move { to, from, len } => Inst::Move {
            to: ma(to),
            from: ma(from),
            len: map_copy_len(len, val_map),
        },
        Inst::Case { result, address } => Inst::Case {
            result: mv(result),
            address: ma(address),
        },
        Inst::SetCase { address, case } => Inst::SetCase {
            address: ma(address),
            case,
        },
        Inst::Step { fail } => Inst::Step { fail: mb(fail) },
        Inst::LayoutConst { result, query } => Inst::LayoutConst {
            result: mv(result),
            query,
        },
        Inst::CompactWidth { result, word, ty } => Inst::CompactWidth {
            result: mv(result),
            word: mv(word),
            ty,
        },
        Inst::Simd {
            result,
            op,
            first,
            second,
            fail,
        } => Inst::Simd {
            result: mv(result),
            op,
            first: mv(first),
            second: second.map(mv),
            fail: mb(fail),
        },
        Inst::SimdTernary {
            result,
            op,
            left,
            right,
            third,
        } => Inst::SimdTernary {
            result: mv(result),
            op,
            left: mv(left),
            right: mv(right),
            third: mv(third),
        },
        Inst::SimdShuffle {
            result,
            left,
            right,
            lanes,
        } => Inst::SimdShuffle {
            result: mv(result),
            left: mv(left),
            right: mv(right),
            lanes,
        },
        Inst::SimdExtract {
            result,
            operand,
            index,
        } => Inst::SimdExtract {
            result: mv(result),
            operand: mv(operand),
            index,
        },
        Inst::PutLanes { to, vector, count } => Inst::PutLanes {
            to: ma(to),
            vector: mv(vector),
            count: mv(count),
        },
        inst @ (Inst::BuiltinUse { .. } | Inst::LoopIteration) => inst,
        Inst::Prefetch { data, offset } => Inst::Prefetch {
            data: mv(data),
            offset: mv(offset),
        },
        other => unreachable!("ineligible self-inline inst: {other:?}"),
    }
}

fn remap_edge(
    orig: &Body,
    edge_id: EdgeId,
    val_map: &[Option<ValueId>],
    block_map: &[BlockId],
    body: &mut Body,
) -> EdgeId {
    let e = &orig.edges[edge_id.index()];
    let args: Vec<ValueId> = e
        .args
        .get(&orig.pools.values)
        .unwrap()
        .iter()
        .map(|&v| map_val(v, val_map))
        .collect();
    let range = PoolRange::push(&mut body.pools.values, args);
    let id = EdgeId(body.edges.len() as u32);
    body.edges.push(Edge {
        target: map_block(e.target, block_map),
        args: range,
        cold: e.cold,
    });
    id
}

fn inline_one_level(func_id: FuncId, _sig: &c::Signature, body: &mut Body) {
    let orig = body.clone();
    let orig_self_calls: HashSet<CallId> = orig
        .calls
        .iter()
        .enumerate()
        .filter_map(|(i, c)| (c.callee == Callee::Direct(func_id)).then_some(CallId(i as u32)))
        .collect();
    let orig_b0_params: Vec<ValueId> = orig.blocks[0]
        .params
        .get(&orig.pools.values)
        .unwrap()
        .to_vec();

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

    for orig_b in 0..orig.blocks.len() {
        let mut cur_b = orig_b;
        while let Some(pos) = block_insts[cur_b].iter().position(
            |(inst, _)| matches!(inst, Inst::Call { call } if orig_self_calls.contains(call)),
        ) {
            let Inst::Call { call } = block_insts[cur_b][pos].0 else {
                unreachable!("position matched Inst::Call in orig_self_calls")
            };
            let call_site = body.calls[call.index()].clone();
            let call_args: Vec<Arg> = call_site.args.get(&body.pools.args).unwrap().to_vec();
            let call_results: Vec<ValueId> =
                call_site.results.get(&body.pools.values).unwrap().to_vec();

            let suffix = block_insts[cur_b].split_off(pos + 1);
            block_insts[cur_b].pop();
            let orig_term =
                std::mem::replace(&mut body.terminators[cur_b], Terminator::Unreachable);
            let orig_decision = body.blocks[cur_b].decision;
            let orig_anchor = body.blocks[cur_b].anchor;

            let cont_b = BlockId(body.blocks.len() as u32);
            let cont_params = PoolRange::push(&mut body.pools.values, call_results);
            body.blocks.push(Block {
                params: cont_params,
                insts: PoolRange::EMPTY,
                anchor: orig_anchor,
                decision: orig_decision,
            });
            body.terminators.push(orig_term);
            block_insts.push(suffix);

            let mut val_map: Vec<Option<ValueId>> = vec![None; orig.values.len()];
            let mut addr_param_map: Vec<Option<AddressId>> = vec![None; orig.values.len()];
            for (&orig_p, &arg) in orig_b0_params.iter().zip(&call_args) {
                match arg {
                    Arg::Value(v) => val_map[orig_p.index()] = Some(v),
                    Arg::Address(a) => addr_param_map[orig_p.index()] = Some(a),
                }
            }
            for (v_idx, &ty) in orig.values.iter().enumerate() {
                if val_map[v_idx].is_none() && addr_param_map[v_idx].is_none() {
                    let id = ValueId(body.values.len() as u32);
                    body.values.push(ty);
                    val_map[v_idx] = Some(id);
                }
            }

            let mut slot_map = Vec::with_capacity(orig.slots.len());
            for &s_ty in &orig.slots {
                let id = SlotId(body.slots.len() as u32);
                body.slots.push(s_ty);
                slot_map.push(id);
            }

            let mut addr_map = Vec::with_capacity(orig.addresses.len());
            let base_addr = body.addresses.len() as u32;
            for i in 0..orig.addresses.len() {
                addr_map.push(AddressId(base_addr + i as u32));
            }
            for a in &orig.addresses {
                let base = match a.base {
                    AddressBase::Slot(s) => AddressBase::Slot(slot_map[s.index()]),
                    AddressBase::Value(v) => {
                        if let Some(a_arg) = addr_param_map[v.index()] {
                            AddressBase::Address(a_arg)
                        } else {
                            AddressBase::Value(map_val(v, &val_map))
                        }
                    }
                    AddressBase::Address(p) => AddressBase::Address(addr_map[p.index()]),
                };
                let steps: Vec<Step> = a
                    .steps
                    .get(&orig.pools.steps)
                    .unwrap()
                    .iter()
                    .map(|&step| match step {
                        Step::Index(v) => Step::Index(map_val(v, &val_map)),
                        Step::Element(v) => Step::Element(map_val(v, &val_map)),
                        Step::Byte(v) => Step::Byte(map_val(v, &val_map)),
                        other => other,
                    })
                    .collect();
                let steps = PoolRange::push(&mut body.pools.steps, steps);
                body.addresses.push(AddressInfo {
                    base,
                    steps,
                    ty: a.ty,
                });
            }

            let mut block_map = Vec::with_capacity(orig.blocks.len());
            block_map.push(BlockId(cur_b as u32));
            for orig_bi in 1..orig.blocks.len() {
                let new_bi = BlockId(body.blocks.len() as u32);
                block_map.push(new_bi);
                let params: Vec<ValueId> = orig.blocks[orig_bi]
                    .params
                    .get(&orig.pools.values)
                    .unwrap()
                    .iter()
                    .map(|&v| map_val(v, &val_map))
                    .collect();
                let params = PoolRange::push(&mut body.pools.values, params);
                body.blocks.push(Block {
                    params,
                    insts: PoolRange::EMPTY,
                    anchor: orig.blocks[orig_bi].anchor,
                    decision: false,
                });
                body.terminators.push(Terminator::Unreachable);
                block_insts.push(Vec::new());
            }

            let mut call_map = Vec::with_capacity(orig.calls.len());
            for c in &orig.calls {
                let args: Vec<Arg> = c
                    .args
                    .get(&orig.pools.args)
                    .unwrap()
                    .iter()
                    .map(|&arg| match arg {
                        Arg::Value(v) => Arg::Value(map_val(v, &val_map)),
                        Arg::Address(a) => Arg::Address(map_addr(a, &addr_map)),
                    })
                    .collect();
                let results: Vec<ValueId> = c
                    .results
                    .get(&orig.pools.values)
                    .unwrap()
                    .iter()
                    .map(|&v| map_val(v, &val_map))
                    .collect();
                let args = PoolRange::push(&mut body.pools.args, args);
                let results = PoolRange::push(&mut body.pools.values, results);
                let id = CallId(body.calls.len() as u32);
                body.calls.push(CallSite {
                    callee: c.callee,
                    signature: c.signature,
                    args,
                    results,
                    fail: map_opt_block(c.fail, &block_map),
                    cold: c.cold,
                });
                call_map.push(id);
            }

            body.blocks[cur_b].decision = false;
            body.blocks[cur_b].anchor = orig.blocks[0].anchor;
            for orig_bi in 0..orig.blocks.len() {
                let dst_b = block_map[orig_bi].index();
                let start = orig.blocks[orig_bi].insts.start as usize;
                let end = start + orig.blocks[orig_bi].insts.len as usize;
                for i in start..end {
                    let inst = &orig.insts[i];
                    if matches!(inst, Inst::StackCheck { .. }) {
                        continue;
                    }
                    let mapped =
                        remap_inst(inst, &val_map, &slot_map, &addr_map, &block_map, &call_map);
                    let anchor = orig.inst_anchors.get(i).copied().flatten();
                    block_insts[dst_b].push((mapped, anchor));
                }
                let term = match &orig.terminators[orig_bi] {
                    Terminator::Jump(e) => {
                        Terminator::Jump(remap_edge(&orig, *e, &val_map, &block_map, body))
                    }
                    Terminator::Branch { condition, yes, no } => Terminator::Branch {
                        condition: map_val(*condition, &val_map),
                        yes: remap_edge(&orig, *yes, &val_map, &block_map, body),
                        no: remap_edge(&orig, *no, &val_map, &block_map, body),
                    },
                    Terminator::Switch {
                        value,
                        arms,
                        otherwise,
                    } => {
                        let mapped_arms: Vec<SwitchArm> = arms
                            .get(&orig.pools.arms)
                            .unwrap()
                            .iter()
                            .map(|arm| SwitchArm {
                                value: arm.value,
                                edge: remap_edge(&orig, arm.edge, &val_map, &block_map, body),
                            })
                            .collect();
                        let arms = PoolRange::push(&mut body.pools.arms, mapped_arms);
                        let otherwise = remap_edge(&orig, *otherwise, &val_map, &block_map, body);
                        Terminator::Switch {
                            value: map_val(*value, &val_map),
                            arms,
                            otherwise,
                        }
                    }
                    Terminator::Return(vals) => {
                        let args: Vec<ValueId> = vals
                            .get(&orig.pools.values)
                            .unwrap()
                            .iter()
                            .map(|&v| map_val(v, &val_map))
                            .collect();
                        let range = PoolRange::push(&mut body.pools.values, args);
                        let edge_id = EdgeId(body.edges.len() as u32);
                        body.edges.push(Edge {
                            target: cont_b,
                            args: range,
                            cold: false,
                        });
                        Terminator::Jump(edge_id)
                    }
                    Terminator::Unreachable => Terminator::Unreachable,
                    Terminator::Raise { cause, cleanup } => {
                        let mut cause = *cause;
                        cause.addresses_mut(|a| *a = map_addr(*a, &addr_map));
                        if let RaiseCause::Capacity {
                            requested,
                            available,
                        } = &mut cause
                        {
                            *requested = map_val(*requested, &val_map);
                            *available = map_val(*available, &val_map);
                        }
                        Terminator::Raise {
                            cause,
                            cleanup: map_opt_block(*cleanup, &block_map),
                        }
                    }
                    Terminator::Propagate => Terminator::Propagate,
                };
                body.terminators[dst_b] = term;
            }

            cur_b = cont_b.index();
        }
    }

    let keep_anchors = !body.inst_anchors.is_empty();
    repack_insts(body, block_insts, keep_anchors);
}

fn repack_insts(
    body: &mut Body,
    block_insts: Vec<Vec<(Inst, Option<Anchor>)>>,
    keep_anchors: bool,
) {
    body.insts.clear();
    body.inst_anchors.clear();
    for (b, rows) in body.blocks.iter_mut().zip(block_insts) {
        let start = body.insts.len() as u32;
        for (inst, anchor) in rows {
            body.insts.push(inst);
            if keep_anchors {
                body.inst_anchors.push(anchor);
            }
        }
        b.insts = PoolRange::new(start, body.insts.len() as u32 - start);
    }
}
