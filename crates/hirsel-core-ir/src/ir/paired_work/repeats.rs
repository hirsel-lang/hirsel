//! Native scalar repeats. A single admission precedes the loop. Each latch
//! checks the completed byte count against the cursor's next exclusive end.
//! No call, ownership transfer or separately metered step can intervene.
use crate::*;
use hirsel_core_ids::work_steps::table;

#[derive(Clone, Copy)]
pub struct Repeat {
    pub row: usize,
    /// Nonempty fixed extent covered by the first offer, even on a miss.
    pub single: Option<u64>,
    pub units: ValueId,
    pub work: hirsel_core_ids::work_steps::Work,
    pub index: ValueId,
    pub bound: ValueId,
    pub initial: ValueId,
    pub next: ValueId,
    pub width: u64,
    pub fail: Option<BlockId>,
}

impl Repeat {
    // All nonterminal ends are quantum multiples. A scalar column item
    // consumes its value width plus one logical unit, so an offer may
    // stop inside the next item. Its source is loop invariant. Keep that
    // partial item in the frame and store only complete items (floor of
    // end / width). The terminal end is an exact multiple of width.
    pub fn split_item(self) -> bool {
        !self.width.is_power_of_two()
    }
}

#[derive(Default)]
pub struct Repeats {
    pub starts: std::collections::BTreeMap<usize, Repeat>,
    pub exits: std::collections::BTreeMap<usize, Repeat>,
    pub latches: std::collections::BTreeMap<usize, Repeat>,
}

pub(super) fn repeats(module: &Module, body: &Body, constants: &[Option<u64>]) -> Repeats {
    let mut plan = Repeats::default();
    let mut incoming = vec![0; body.blocks.len()];
    incoming[0] = 1;
    let mut defs = vec![None; body.values.len()];
    for (i, b) in body.blocks.iter().enumerate() {
        ir::for_each_successor(body, i, |next| incoming[next.index()] += 1);
        for inst in b.insts.get(&body.insts).unwrap() {
            if let Inst::IntArith { result, .. }
            | Inst::Unary { result, .. }
            | Inst::Binary { result, .. } = *inst
            {
                defs[result.index()] = Some(inst);
            }
        }
    }
    let flow = dominance::Flow::new(body);
    for (pre, term) in body.terminators.iter().enumerate() {
        let Terminator::Jump(edge) = term else {
            continue;
        };
        if let Some((latch, repeat)) = recognize(
            module,
            body,
            pre,
            &body.edges[edge.index()],
            constants,
            &incoming,
            &defs,
            &flow,
        ) {
            plan.starts.insert(repeat.row, repeat);
            plan.exits
                .insert(body.edges[edge.index()].target.index(), repeat);
            plan.latches.insert(latch, repeat);
        }
    }
    plan
}

fn recognize(
    module: &Module,
    body: &Body,
    pre: usize,
    entry: &Edge,
    constants: &[Option<u64>],
    incoming: &[usize],
    defs: &[Option<&Inst>],
    flow: &dominance::Flow<'_>,
) -> Option<(usize, Repeat)> {
    let value = |v: ValueId| constants[v.index()];
    let rows = |i: usize| body.blocks[i].insts.get(&body.insts);
    let params = |i: usize| body.blocks[i].params.get(&body.pools.values);
    let args = entry.args.get(&body.pools.values)?;
    let initial = args.first()?;
    if args.len() > 2 {
        return None;
    }
    let header = entry.target.index();
    let index = params(header)?.first()?;
    if params(header)?.len() != args.len() {
        return None;
    }
    let [
        Inst::Compare {
            result,
            op: CompareOp::Lt,
            left,
            right: bound,
        },
    ] = rows(header)?
    else {
        return None;
    };
    let Terminator::Branch { condition, yes, no } = body.terminators[header] else {
        return None;
    };
    let latch = body.edges[yes.index()].target.index();
    if incoming[header] != 2
        || incoming[latch] != 1
        || !params(latch)?.is_empty()
        || *result != condition
        || index != left
        || header == latch
        || latch == pre
        || header == pre
        || body.edges[no.index()].target.index() == latch
        || body.values[index.index()] != Ty::Scalar(Scalar::U64)
    {
        return None;
    }
    let Terminator::Jump(back) = body.terminators[latch] else {
        return None;
    };
    let back = &body.edges[back.index()];
    let next = back.args.get(&body.pools.values)?.first()?;
    if back.target != entry.target {
        return None;
    }
    let [
        prefix @ ..,
        Inst::Store {
            address,
            value: stored,
        },
        Inst::IntArith {
            result,
            op: ArithOp::Add,
            mode: ArithMode::Wrapping,
            left,
            right,
            ..
        },
    ] = rows(latch)?
    else {
        return None;
    };
    if result != next
        || left != index
        || value(*right) != Some(1)
        || prefix.is_empty()
        || !prefix.iter().all(|i| match *i {
            Inst::Address { address: a, .. } => a == *address || !i.can_fail(body),
            Inst::Binary {
                op: BinaryOp::Shr,
                right,
                left,
                ..
            } => body.values[left.index()] == Ty::Scalar(Scalar::U64) && value(right) == Some(8),
            Inst::Binary {
                op: BinaryOp::BitOr | BinaryOp::BitAnd,
                ..
            }
            | Inst::Convert {
                mode: ConvertMode::Truncate,
                ..
            }
            | Inst::IntArith {
                mode: ArithMode::Wrapping,
                ..
            } => !i.can_fail(body),
            _ => false,
        })
    {
        return None;
    }
    let PlaceTy::Value(Ty::Scalar(s)) = body.addresses[address.index()].ty else {
        return None;
    };
    let mut width = s.size();
    let mut work = table::COPY;
    let dest = &body.addresses[address.index()];
    if !matches!(prefix.last(), Some(Inst::Address{address:a,..}) if a==address)
        || table::COPY.quantum() % width != 0
    {
        return None;
    }
    match dest.steps.get(&body.pools.steps)? {
        [Step::Deref, Step::Byte(i)] if i == index && width == 1 => {}
        [Step::Deref, Step::Field(0), Step::Index(i)] if i == index => {
            // The body contains just the column address, store and
            // increment. No load or second carried value can change the
            // scalar while a partial item spans two offers.
            if !prefix.iter().all(|i| matches!(i, Inst::Address { .. }))
                || args.len() != 1
                || stored == index
                || width >= table::COLUMNS_FILL.quantum()
            {
                return None;
            }
            width += 1;
            work = table::COLUMNS_FILL;
        }
        [Step::Deref, Step::Index(i)] | [Step::Field(0), Step::Deref, Step::Index(i)]
            if i == index => {}
        [Step::Field(0), Step::Element(i) | Step::Index(i)] if i == index => {
            // Fixed arrays retain the original checked address. Verify its
            // complete range before allowing an outstanding leaf debit.
            let place = match dest.base {
                AddressBase::Slot(slot) => body.slots[slot.index()],
                AddressBase::Address(a) => body.addresses[a.index()].ty,
                AddressBase::Value(v) => {
                    let Ty::Ptr(pt) = body.values[v.index()] else {
                        return None;
                    };
                    let Pointee::Place(p) = module.pointees[pt.index()] else {
                        return None;
                    };
                    p
                }
            };
            let PlaceTy::Declared(row) = place else {
                return None;
            };
            let hirsel_core_layout::FieldTy::Array(elem, len) =
                &module.types[row.index()].fields(None)?.first()?.ty
            else {
                return None;
            };
            if elem.as_ref() != &hirsel_core_layout::FieldTy::Scalar(s) || value(*bound)? > *len {
                return None;
            }
        }
        _ => return None,
    }
    let instructions = rows(pre)?;
    let pos = instructions
        .iter()
        .rposition(|i| !matches!(i, Inst::Const { .. }))?;
    let Inst::Call { call } = instructions[pos] else {
        return None;
    };
    let site = &body.calls[call.index()];
    if site.callee != Callee::Runtime(RtOp::WorkSteps) {
        return None;
    }
    let [Arg::Value(bytes), Arg::Value(shift), Arg::Value(weight)] =
        site.args.get(&body.pools.args)?
    else {
        return None;
    };
    if value(*shift)? != u64::from(work.shift) || value(*weight)? != 0 {
        return None;
    }
    let count = if value(*initial) == Some(0) {
        *bound
    } else {
        let Inst::IntArith {
            op: ArithOp::Add,
            mode: ArithMode::Checked,
            left,
            right,
            flag: Some(over),
            ..
        } = defs[bound.index()]?
        else {
            return None;
        };
        // The checked end must have passed its overflow guard. This proves
        // exactly count iterations, even for an append to a nonempty list.
        let guarded = body.terminators.iter().any(|term| {
            let Terminator::Branch { condition, yes, .. } = term else { return false };
            let Some(Inst::Binary { op: BinaryOp::BitAnd, left: ok, .. }) = defs[condition.index()] else { return false };
            let good = body.edges[yes.index()].target.index();
            matches!(defs[ok.index()], Some(Inst::Unary { op: UnaryOp::Not, operand, .. }) if operand == over)
                && incoming[good] == 1 && flow.block_dominates(good, pre)
        });
        if left != initial || !guarded {
            return None;
        }
        *right
    };
    let stride_matches = |v: ValueId| {
        value(v) == Some(width)
            || (work == table::COLUMNS_FILL
                && matches!(defs[v.index()], Some(Inst::IntArith{op:ArithOp::Add,mode:ArithMode::Saturating,left,right,..}) if value(*left)==Some(width-1) && value(*right)==Some(1)))
    };
    if !(width == 1 && *bytes == count)
        && !matches!(defs[bytes.index()],Some(Inst::IntArith{op:ArithOp::Mul,mode:ArithMode::Saturating,left,right,..}) if *left==count && stride_matches(*right))
        && value(*bytes)? != value(count)?.checked_mul(width)?
    {
        return None;
    }
    Some((
        latch,
        Repeat {
            row: body.blocks[pre].insts.start as usize + pos,
            single: value(*bytes)
                .filter(|&n| n != 0 && n <= work.quantum())
                .map(|n| work.steps(n)),
            units: *bytes,
            work,
            index: *index,
            bound: *bound,
            initial: *initial,
            next: *next,
            width,
            fail: site.fail,
        },
    ))
}
