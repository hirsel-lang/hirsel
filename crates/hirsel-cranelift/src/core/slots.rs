use super::*;
use hirsel_core_ir::extent::ReturnSlots;

#[derive(Clone, Copy)]
pub(super) enum PromotedAddress {
    ScalarSlot(SlotId),
    CarrierSlot(SlotId),
    CarrierWord(SlotId, usize),
    CarrierDeref(SlotId),
}

pub(super) struct SlotPlan {
    pub scalar: Vec<bool>,
    pub carrier: Vec<bool>,
    pub addresses: Vec<Option<PromotedAddress>>,
    pub invariant_params: Vec<bool>,
}

#[derive(Clone, Copy)]
enum RawRoot {
    None,
    Direct(SlotId),
    SeqWord(SlotId, usize),
    Deref(SlotId),
    Other(SlotId),
}

fn seq_word_index(word: SeqWord) -> usize {
    match word {
        SeqWord::Data => 0,
        SeqWord::Len => 1,
        SeqWord::Cap => 2,
    }
}

fn resolve_raw(body: &Body, id: AddressId, memo: &mut [Option<RawRoot>]) -> RawRoot {
    if let Some(root) = memo[id.index()] {
        return root;
    }
    let a = &body.addresses[id.index()];
    let base = match a.base {
        AddressBase::Slot(s) => RawRoot::Direct(s),
        AddressBase::Value(_) => RawRoot::None,
        AddressBase::Address(parent) => resolve_raw(body, parent, memo),
    };
    let steps = a.steps.get(&body.pools.steps).unwrap();
    let root = match base {
        RawRoot::None => RawRoot::None,
        RawRoot::Deref(_) => RawRoot::None,
        RawRoot::Other(s) => RawRoot::Other(s),
        RawRoot::SeqWord(s, w) => {
            if steps.is_empty() {
                RawRoot::SeqWord(s, w)
            } else {
                RawRoot::Other(s)
            }
        }
        RawRoot::Direct(s) => match steps {
            [] => RawRoot::Direct(s),
            [Step::Seq(w)] => RawRoot::SeqWord(s, seq_word_index(*w)),
            [Step::Deref, ..] => RawRoot::Deref(s),
            _ => RawRoot::Other(s),
        },
    };
    memo[id.index()] = Some(root);
    root
}

pub(super) fn analyze(
    input: &c::Module,
    layouts: &[hirsel_core_layout::RecipeRow],
    body: &Body,
    returns: &ReturnSlots,
    fills: &[Option<c::fills::Fill>],
) -> SlotPlan {
    let n_slots = body.slots.len();
    let mut scalar = vec![false; n_slots];
    let mut carrier = vec![false; n_slots];
    for (i, &s) in body.slots.iter().enumerate() {
        if returns.slots.get(i) == Some(&true) {
            continue;
        }
        match s {
            PlaceTy::Value(t) if !matches!(t, Ty::Vector(_)) => scalar[i] = true,
            PlaceTy::Declared(_)
                if place::is_carrier_slot(input, s)
                    && matches!(place::storage(input, layouts, s), Ok((24, _))) =>
            {
                carrier[i] = true;
            }
            _ => {}
        }
    }

    let mut memo = vec![None; body.addresses.len()];
    let raw: Vec<RawRoot> = (0..body.addresses.len())
        .map(|i| resolve_raw(body, AddressId(i as u32), &mut memo))
        .collect();

    let disqualify = |a: AddressId, scalar: &mut [bool], carrier: &mut [bool]| match raw[a.index()]
    {
        RawRoot::Direct(s) | RawRoot::SeqWord(s, _) | RawRoot::Other(s) => {
            scalar[s.index()] = false;
            carrier[s.index()] = false;
        }
        RawRoot::None | RawRoot::Deref(_) => {}
    };

    for &r in &raw {
        match r {
            RawRoot::Other(s) => {
                scalar[s.index()] = false;
                carrier[s.index()] = false;
            }
            RawRoot::SeqWord(s, _) | RawRoot::Deref(s) => {
                scalar[s.index()] = false;
            }
            RawRoot::None | RawRoot::Direct(_) => {}
        }
    }

    for address in body.frame_obligations() {
        disqualify(address, &mut scalar, &mut carrier);
    }
    for fill in fills.iter().flatten() {
        disqualify(fill.store, &mut scalar, &mut carrier);
        if let c::fills::FillAccess::Carrier { address } = fill.access {
            disqualify(address, &mut scalar, &mut carrier);
        }
    }

    for inst in &body.insts {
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
            | Inst::StorageLive { .. }
            | Inst::StorageDead { .. }
            | Inst::UpdateMask { .. }
            | Inst::Free { .. }
            | Inst::RegionOpen { .. }
            | Inst::RegionClose { .. }
            | Inst::Trim { .. }
            | Inst::LimitEnter { .. }
            | Inst::LimitExit
            | Inst::Share { .. }
            | Inst::Release { .. }
            | Inst::TryUnwrap { .. }
            | Inst::Step { .. }
            | Inst::LayoutConst { .. }
            | Inst::CompactWidth { .. }
            | Inst::Simd { .. }
            | Inst::SimdTernary { .. }
            | Inst::SimdShuffle { .. }
            | Inst::SimdExtract { .. }
            | Inst::BuiltinUse { .. }
            | Inst::LoopIteration
            | Inst::Prefetch { .. }
            | Inst::StackCheck { .. } => {}
            Inst::Read {
                result,
                address,
                mode,
            } => {
                let res_ty = ty(body.values[result.index()]);
                match raw[address.index()] {
                    RawRoot::Direct(s) => {
                        carrier[s.index()] = false;
                        let PlaceTy::Value(slot_t) = body.slots[s.index()] else {
                            scalar[s.index()] = false;
                            continue;
                        };
                        if !matches!(mode, c::ReadMode::Bits | c::ReadMode::Take)
                            || res_ty != ty(slot_t)
                        {
                            scalar[s.index()] = false;
                        }
                    }
                    RawRoot::SeqWord(s, _) => {
                        if !matches!(mode, c::ReadMode::Bits | c::ReadMode::Take)
                            || res_ty != types::I64
                        {
                            carrier[s.index()] = false;
                        }
                    }
                    RawRoot::None | RawRoot::Deref(_) | RawRoot::Other(_) => {}
                }
            }
            Inst::Store { address, value } => {
                let val_ty = ty(body.values[value.index()]);
                match raw[address.index()] {
                    RawRoot::Direct(s) => {
                        carrier[s.index()] = false;
                        let PlaceTy::Value(slot_t) = body.slots[s.index()] else {
                            scalar[s.index()] = false;
                            continue;
                        };
                        if val_ty != ty(slot_t) {
                            scalar[s.index()] = false;
                        }
                    }
                    RawRoot::SeqWord(s, _) => {
                        if val_ty != types::I64 {
                            carrier[s.index()] = false;
                        }
                    }
                    RawRoot::None | RawRoot::Deref(_) | RawRoot::Other(_) => {}
                }
            }
            Inst::Carrier { to, kind } => {
                match raw[to.index()] {
                    RawRoot::Direct(s) => {
                        scalar[s.index()] = false;
                        if matches!(kind, c::CarrierKind::StaticLocator { .. }) {
                            carrier[s.index()] = false;
                        }
                    }
                    _ => disqualify(to, &mut scalar, &mut carrier),
                }
                match kind {
                    c::CarrierKind::Slice { from, .. } => match raw[from.index()] {
                        RawRoot::Direct(s) => {
                            scalar[s.index()] = false;
                            if c::carrier_edge(&input.types, body.addresses[from.index()].ty)
                                .is_none()
                            {
                                carrier[s.index()] = false;
                            }
                        }
                        _ => disqualify(from, &mut scalar, &mut carrier),
                    },
                    c::CarrierKind::Column { from, .. }
                    | c::CarrierKind::MapGroups { from }
                    | c::CarrierKind::LocatorWindow { from }
                    | c::CarrierKind::FrozenView { from } => match raw[from.index()] {
                        RawRoot::Direct(s) => scalar[s.index()] = false,
                        _ => disqualify(from, &mut scalar, &mut carrier),
                    },
                    c::CarrierKind::Frame { storage, .. } => {
                        disqualify(storage, &mut scalar, &mut carrier);
                    }
                    c::CarrierKind::Empty
                    | c::CarrierKind::MapStrongEmpty
                    | c::CarrierKind::Block { .. }
                    | c::CarrierKind::StaticLocator { .. }
                    | c::CarrierKind::Static { .. }
                    | c::CarrierKind::StaticComputed { .. }
                    | c::CarrierKind::DescriptorIdentity { .. }
                    | c::CarrierKind::DescriptorRevision { .. } => {}
                }
            }
            Inst::Call { call } => {
                let site = &body.calls[call.index()];
                if let Callee::Closure(addr) = site.callee {
                    disqualify(addr, &mut scalar, &mut carrier);
                }
                for arg in site.args.get(&body.pools.args).unwrap() {
                    if let Arg::Address(a) = *arg {
                        disqualify(a, &mut scalar, &mut carrier);
                    }
                }
            }
            Inst::Alloc { place, .. } => {
                if let AllocPlace::LentFrame(a) = place {
                    disqualify(a, &mut scalar, &mut carrier);
                }
            }
            Inst::Pointer { address, .. }
            | Inst::FrameAdmit {
                storage: address, ..
            }
            | Inst::FrameActive {
                storage: address, ..
            }
            | Inst::FrameRefund { storage: address }
            | Inst::Grow {
                carrier: address, ..
            }
            | Inst::Case { address, .. }
            | Inst::SetCase { address, .. }
            | Inst::Drop { address, .. }
            | Inst::PromoteFrame { carrier: address }
            | Inst::PutLanes { to: address, .. }
            | Inst::Closure { to: address, .. }
            | Inst::SeqTruncate {
                carrier: address, ..
            } => disqualify(address, &mut scalar, &mut carrier),
            Inst::Copy { to, from, .. }
            | Inst::Move { to, from, .. }
            | Inst::SeqPush {
                carrier: to, from, ..
            }
            | Inst::SeqPop {
                carrier: to,
                to: from,
            }
            | Inst::Exchange { a: to, b: from } => {
                disqualify(to, &mut scalar, &mut carrier);
                disqualify(from, &mut scalar, &mut carrier);
            }
        }
    }

    for term in &body.terminators {
        if let Terminator::Raise { cause, .. } = term {
            cause
                .addresses()
                .for_each(|a| disqualify(a, &mut scalar, &mut carrier));
        }
    }

    let addresses: Vec<Option<PromotedAddress>> = raw
        .into_iter()
        .map(|r| match r {
            RawRoot::Direct(s) if scalar[s.index()] => Some(PromotedAddress::ScalarSlot(s)),
            RawRoot::Direct(s) if carrier[s.index()] => Some(PromotedAddress::CarrierSlot(s)),
            RawRoot::SeqWord(s, w) if carrier[s.index()] => {
                Some(PromotedAddress::CarrierWord(s, w))
            }
            RawRoot::Deref(s) if carrier[s.index()] => Some(PromotedAddress::CarrierDeref(s)),
            _ => None,
        })
        .collect();

    let mut invariant_params = vec![false; body.values.len()];
    let mut has_memory_writes = fills.iter().any(Option::is_some);
    if !has_memory_writes {
        for inst in &body.insts {
            match *inst {
                Inst::Store { address, .. } => {
                    if !matches!(
                        addresses[address.index()],
                        Some(PromotedAddress::ScalarSlot(_) | PromotedAddress::CarrierWord(_, _))
                    ) {
                        has_memory_writes = true;
                        break;
                    }
                }
                Inst::Carrier { to, .. } => {
                    if !matches!(addresses[to.index()], Some(PromotedAddress::CarrierSlot(_))) {
                        has_memory_writes = true;
                        break;
                    }
                }
                Inst::Call { .. }
                | Inst::Copy { .. }
                | Inst::Move { .. }
                | Inst::Drop { .. }
                | Inst::Alloc { .. }
                | Inst::Grow { .. }
                | Inst::SeqPush { .. }
                | Inst::SeqPop { .. }
                | Inst::SetCase { .. }
                | Inst::PutLanes { .. }
                | Inst::Closure { .. }
                | Inst::Exchange { .. }
                | Inst::Release { .. }
                | Inst::LimitEnter { .. }
                | Inst::LimitExit => {
                    has_memory_writes = true;
                    break;
                }
                _ => {}
            }
        }
    }
    if !has_memory_writes && let Some(entry) = body.blocks.first() {
        let entry_params = entry.params.get(&body.pools.values).unwrap();
        for inst in entry.insts.get(&body.insts).unwrap() {
            let Inst::Read { address, .. } = *inst else {
                continue;
            };
            let mut cur = address;
            let mut all_safe = true;
            let root = loop {
                let a = &body.addresses[cur.index()];
                let steps = a.steps.get(&body.pools.steps).unwrap();
                if !steps
                    .iter()
                    .all(|s| matches!(s, Step::Seq(_) | Step::Field(_) | Step::Deref))
                {
                    all_safe = false;
                    break None;
                }
                match a.base {
                    AddressBase::Value(v) => break Some(v),
                    AddressBase::Address(p) => cur = p,
                    AddressBase::Slot(_) => break None,
                }
            };
            if all_safe
                && let Some(param) = root
                && entry_params.contains(&param)
            {
                invariant_params[param.index()] = true;
            }
        }
    }

    SlotPlan {
        scalar,
        carrier,
        addresses,
        invariant_params,
    }
}

pub(super) fn should_emit_step_free(
    body: &Body,
    order: &[usize],
    tables: &Tables<'_>,
    empty_bounds: &c::byte_scopes::NativeRows,
    has_law: bool,
    has_coverage: bool,
) -> bool {
    if !tables.optimized
        || tables.component
        || has_law
        || has_coverage
        || body.insts.len() > 512
        || !empty_bounds.is_empty()
        || !body.frame_obligations().is_empty()
        || body.edges.iter().any(|e| e.target == BlockId(0))
    {
        return false;
    }

    let mut total_steps = 0usize;
    for inst in &body.insts {
        match *inst {
            Inst::Step { .. } => total_steps += 1,
            Inst::LimitEnter { .. } | Inst::LimitExit => return false,
            Inst::Call { call } => {
                if let Callee::Runtime(op) = body.calls[call.index()].callee
                    && matches!(
                        op,
                        RtOp::StepEnter
                            | RtOp::StepEnterClamped
                            | RtOp::StepLeave
                            | RtOp::StepCatch
                            | RtOp::StepRoom
                            | RtOp::StepPaid
                            | RtOp::StepRemaining
                            | RtOp::WorkSteps
                    )
                {
                    return false;
                }
            }
            _ => {}
        }
    }

    if total_steps == 0 {
        return false;
    }
    if total_steps >= 2 {
        return true;
    }

    let mut rpo_pos = vec![usize::MAX; body.blocks.len()];
    for (pos, &b) in order.iter().enumerate() {
        rpo_pos[b] = pos;
    }
    for &b in order {
        let pos = rpo_pos[b];
        let mut has_backedge = false;
        let mut check_edge = |e: EdgeId| {
            let target = body.edges[e.index()].target.index();
            if rpo_pos[target] <= pos {
                has_backedge = true;
            }
        };
        match &body.terminators[b] {
            Terminator::Jump(e) => check_edge(*e),
            Terminator::Branch { yes, no, .. } => {
                check_edge(*yes);
                check_edge(*no);
            }
            Terminator::Switch {
                arms, otherwise, ..
            } => {
                check_edge(*otherwise);
                for arm in arms.get(&body.pools.arms).unwrap() {
                    check_edge(arm.edge);
                }
            }
            _ => {}
        }
        if has_backedge {
            return true;
        }
    }
    false
}
