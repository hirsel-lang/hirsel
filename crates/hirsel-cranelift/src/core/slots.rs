use super::*;
use hirsel_core_ir::extent::ReturnSlots;
use hirsel_core_layout::storage::zeroed_slot;

#[derive(Clone, Copy)]
pub(super) enum PromotedAddress {
    ScalarSlot(SlotId),
    CarrierSlot(SlotId),
    CarrierWord(SlotId, usize),
    CarrierDeref(SlotId),
    ResultDirect(usize),
    ResultOkContainer(usize),
    ResultOkField(usize, usize),
}

pub(super) struct SlotPlan {
    pub scalar: Vec<bool>,
    pub carrier: Vec<bool>,
    pub result: Vec<Option<hirsel_core_ir::native_layout::OkResult>>,
    pub result_needs_cold: Vec<bool>,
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

#[derive(Clone, Copy)]
enum ResultRoot {
    None,
    Direct(usize, TypeId),
    OkContainer(usize, u64, TypeId),
    OkField(usize, usize, Ty),
    Cold(usize),
    Bad(usize),
}

impl ResultRoot {
    fn home(self) -> Option<usize> {
        match self {
            Self::None => None,
            Self::Direct(h, _)
            | Self::OkContainer(h, _, _)
            | Self::OkField(h, _, _)
            | Self::Cold(h)
            | Self::Bad(h) => Some(h),
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn step_ok_fields<'a>(
    input: &'a c::Module,
    layouts: &[hirsel_core_layout::RecipeRow],
    ok: hirsel_core_ir::native_layout::OkResult,
    home: usize,
    mut offset: u64,
    mut field_ty: &'a hirsel_core_layout::FieldTy,
    steps: &[Step],
    final_ty: PlaceTy,
) -> ResultRoot {
    for &step in steps {
        let Step::Field(f) = step else {
            return ResultRoot::Bad(home);
        };
        let hirsel_core_layout::FieldTy::Inline(id) = field_ty.projection_type(&input.types) else {
            return ResultRoot::Bad(home);
        };
        let row = &input.types[id.index()];
        if matches!(
            row.repr,
            hirsel_core_layout::Repr::Resource | hirsel_core_layout::Repr::Region
        ) {
            return ResultRoot::Bad(home);
        }
        let hirsel_core_layout::Layout::Fixed(fixed) = &layouts[id.index()].layout else {
            return ResultRoot::Bad(home);
        };
        let Some(fields) = row.fields(None) else {
            return ResultRoot::Bad(home);
        };
        let Some(&field_off) = fixed.offsets.first().and_then(|o| o.get(f as usize)) else {
            return ResultRoot::Bad(home);
        };
        offset += field_off;
        field_ty = &fields[f as usize].ty;
    }
    if let PlaceTy::Value(val_ty) = final_ty {
        if let Some(k) = ok
            .ok
            .fields()
            .iter()
            .position(|&(off, ft)| off == offset && ty(ft) == ty(val_ty))
        {
            return ResultRoot::OkField(home, k, ok.ok.fields()[k].1);
        }
        return ResultRoot::Bad(home);
    }
    if let PlaceTy::Declared(decl) = final_ty
        && let hirsel_core_layout::FieldTy::Inline(id) = field_ty.projection_type(&input.types)
        && id.0 == decl.0
        && !matches!(
            input.types[id.index()].repr,
            hirsel_core_layout::Repr::Resource | hirsel_core_layout::Repr::Region
        )
        && matches!(
            layouts[id.index()].layout,
            hirsel_core_layout::Layout::Fixed(_)
        )
    {
        return ResultRoot::OkContainer(home, offset, decl);
    }
    ResultRoot::Bad(home)
}

#[allow(clippy::too_many_arguments)]
fn resolve_result(
    input: &c::Module,
    layouts: &[hirsel_core_layout::RecipeRow],
    body: &Body,
    result: &[Option<hirsel_core_ir::native_layout::OkResult>],
    result_ty: &[Option<TypeId>],
    canonical: &[usize],
    dest_param: Option<ValueId>,
    addr_pointers: &[Option<AddressId>],
    id: AddressId,
    memo: &mut [Option<ResultRoot>],
) -> ResultRoot {
    if let Some(root) = memo[id.index()] {
        return root;
    }
    let a = &body.addresses[id.index()];
    let base = match a.base {
        AddressBase::Slot(s) => {
            let h = canonical[s.index()];
            if let Some(t) = result_ty[h].filter(|_| result[h].is_some()) {
                ResultRoot::Direct(h, t)
            } else {
                ResultRoot::None
            }
        }
        AddressBase::Value(v) => {
            let dest_home = body.slots.len();
            if dest_param == Some(v) && result[dest_home].is_some() {
                ResultRoot::Direct(dest_home, result_ty[dest_home].unwrap())
            } else if let Some(ptr_addr) = addr_pointers[v.index()] {
                resolve_result(
                    input,
                    layouts,
                    body,
                    result,
                    result_ty,
                    canonical,
                    dest_param,
                    addr_pointers,
                    ptr_addr,
                    memo,
                )
            } else {
                ResultRoot::None
            }
        }
        AddressBase::Address(parent) => resolve_result(
            input,
            layouts,
            body,
            result,
            result_ty,
            canonical,
            dest_param,
            addr_pointers,
            parent,
            memo,
        ),
    };
    let steps = a.steps.get(&body.pools.steps).unwrap();
    let root = match base {
        ResultRoot::None => ResultRoot::None,
        ResultRoot::Bad(h) => ResultRoot::Bad(h),
        ResultRoot::Cold(h) => {
            if steps.iter().any(|s| matches!(s, Step::Byte(_))) {
                ResultRoot::Bad(h)
            } else {
                ResultRoot::Cold(h)
            }
        }
        ResultRoot::OkField(h, k, ft) => {
            if steps.is_empty() {
                ResultRoot::OkField(h, k, ft)
            } else {
                ResultRoot::Bad(h)
            }
        }
        ResultRoot::Direct(h, t) => {
            if steps.is_empty() {
                if a.ty == PlaceTy::Declared(t) {
                    ResultRoot::Direct(h, t)
                } else {
                    ResultRoot::Bad(h)
                }
            } else if let Step::CaseField { case, field } = steps[0] {
                let ok = result[h].unwrap();
                if case != ok.case {
                    if steps[1..].iter().any(|s| matches!(s, Step::Byte(_))) {
                        ResultRoot::Bad(h)
                    } else {
                        ResultRoot::Cold(h)
                    }
                } else if let hirsel_core_layout::Layout::Fixed(fixed) = &layouts[t.index()].layout
                    && let Some(fields) = input.types[t.index()].fields(Some(case))
                    && let Some(&off) = fixed
                        .offsets
                        .get(case as usize)
                        .and_then(|o| o.get(field as usize))
                {
                    step_ok_fields(
                        input,
                        layouts,
                        ok,
                        h,
                        off,
                        &fields[field as usize].ty,
                        &steps[1..],
                        a.ty,
                    )
                } else {
                    ResultRoot::Bad(h)
                }
            } else {
                ResultRoot::Bad(h)
            }
        }
        ResultRoot::OkContainer(h, offset, cur_t) => {
            if steps.is_empty() {
                ResultRoot::OkContainer(h, offset, cur_t)
            } else if let Step::Field(f) = steps[0]
                && let hirsel_core_layout::Layout::Fixed(fixed) = &layouts[cur_t.index()].layout
                && let Some(fields) = input.types[cur_t.index()].fields(None)
                && let Some(&field_off) = fixed.offsets.first().and_then(|o| o.get(f as usize))
            {
                let ok = result[h].unwrap();
                step_ok_fields(
                    input,
                    layouts,
                    ok,
                    h,
                    offset + field_off,
                    &fields[f as usize].ty,
                    &steps[1..],
                    a.ty,
                )
            } else {
                ResultRoot::Bad(h)
            }
        }
    };
    memo[id.index()] = Some(root);
    root
}

#[allow(clippy::too_many_arguments)]
pub(super) fn analyze(
    input: &c::Module,
    layouts: &[hirsel_core_layout::RecipeRow],
    call_layouts: &c::native_layout::CallLayouts,
    private: &[Option<(abi::Signature, cranelift_module::FuncId)>],
    signature: &abi::Signature,
    core_signature: &c::Signature,
    body: &Body,
    returns: &ReturnSlots,
    fills: &[Option<c::fills::Fill>],
) -> SlotPlan {
    let n_slots = body.slots.len();
    let dest_home = n_slots;
    let canonical: Vec<usize> = (0..n_slots)
        .map(|i| {
            if returns.slots.get(i) == Some(&true) {
                dest_home
            } else {
                returns.home(i)
            }
        })
        .collect();
    let compatible = |slot: Ty, access: Ty| match slot {
        Ty::Vector(_) => slot == access,
        _ => ty(slot) == ty(access),
    };
    let mut scalar = vec![false; n_slots];
    let mut carrier = vec![false; n_slots];
    let mut result = vec![None; n_slots + 1];
    let mut result_ty = vec![None; n_slots + 1];
    let mut result_needs_cold = vec![false; n_slots + 1];
    let ok_for_type =
        |t: TypeId| call_layouts.ok_result(&c::Signature::new(Vec::new(), Vec::new(), Some(t)));
    for (i, &s) in body.slots.iter().enumerate() {
        if canonical[i] != i {
            continue;
        }
        match s {
            PlaceTy::Value(_) => scalar[i] = true,
            PlaceTy::Declared(_)
                if place::is_carrier_slot(input, s)
                    && matches!(place::storage(input, layouts, s), Ok((24, _))) =>
            {
                carrier[i] = true;
            }
            PlaceTy::Declared(t)
                if !zeroed_slot(
                    &input.types,
                    &hirsel_core_layout::FieldTy::Inline(hirsel_core_layout::TypeRef(t.0)),
                ) =>
            {
                if let Some(ok) = ok_for_type(t) {
                    result[i] = Some(ok);
                    result_ty[i] = Some(t);
                }
            }
            _ => {}
        }
    }
    for (i, &h) in canonical.iter().enumerate() {
        if h < n_slots && h != i && body.slots[i] != body.slots[h] {
            result[h] = None;
        }
    }
    let mut non_addr_uses = vec![0u32; body.values.len()];
    for a in &body.addresses {
        for &step in a.steps.get(&body.pools.steps).unwrap() {
            if let Step::Byte(v) | Step::Index(v) | Step::Element(v) = step {
                non_addr_uses[v.index()] += 1;
            }
        }
    }
    for (idx, inst) in body.insts.iter().enumerate() {
        if returns.omitted.get(idx) == Some(&true) || matches!(inst, Inst::Address { .. }) {
            continue;
        }
        for op in c::extent::operands(body, inst).0 {
            if op < body.values.len() {
                non_addr_uses[op] += 1;
            }
        }
    }
    for block in 0..body.blocks.len() {
        for op in c::extent::terminator_uses(body, block) {
            if op < body.values.len() {
                non_addr_uses[op] += 1;
            }
        }
    }
    let mut addr_pointers: Vec<Option<AddressId>> = vec![None; body.values.len()];
    for (idx, inst) in body.insts.iter().enumerate() {
        if returns.omitted.get(idx) == Some(&true) {
            continue;
        }
        if let Inst::Pointer {
            result: ptr_val,
            address,
        } = *inst
            && non_addr_uses[ptr_val.index()] == 0
        {
            addr_pointers[ptr_val.index()] = Some(address);
        }
    }

    let mut dest_param = None;
    if let Some(ok) = signature.cold_result()
        && let Some(dest_t) = core_signature.dest
        && !body.edges.iter().any(|e| e.target.0 == 0)
        && let Some(&dp) = body
            .blocks
            .first()
            .and_then(|b| b.params.get(&body.pools.values))
            .and_then(|p| p.first())
        && non_addr_uses[dp.index()] == 0
    {
        let mut eligible = true;
        for (i, &h) in canonical.iter().enumerate() {
            if h == dest_home {
                let PlaceTy::Declared(t) = body.slots[i] else {
                    eligible = false;
                    break;
                };
                if t != dest_t
                    || zeroed_slot(
                        &input.types,
                        &hirsel_core_layout::FieldTy::Inline(hirsel_core_layout::TypeRef(t.0)),
                    )
                {
                    eligible = false;
                    break;
                }
            }
        }
        if eligible {
            result[dest_home] = Some(ok);
            result_ty[dest_home] = Some(dest_t);
            dest_param = Some(dp);
        }
    }

    let mut memo = vec![None; body.addresses.len()];
    let raw: Vec<RawRoot> = (0..body.addresses.len())
        .map(|i| resolve_raw(body, AddressId(i as u32), &mut memo))
        .collect();
    let mut res_memo = vec![None; body.addresses.len()];
    let res_raw: Vec<ResultRoot> = (0..body.addresses.len())
        .map(|i| {
            resolve_result(
                input,
                layouts,
                body,
                &result,
                &result_ty,
                &canonical,
                dest_param,
                &addr_pointers,
                AddressId(i as u32),
                &mut res_memo,
            )
        })
        .collect();
    for &r in &res_raw {
        if let ResultRoot::Bad(h) = r {
            result[h] = None;
        }
    }

    let disqualify = |a: AddressId, scalar: &mut [bool], carrier: &mut [bool]| match raw[a.index()]
    {
        RawRoot::Direct(s) | RawRoot::SeqWord(s, _) | RawRoot::Other(s) => {
            scalar[s.index()] = false;
            carrier[s.index()] = false;
        }
        RawRoot::None | RawRoot::Deref(_) => {}
    };
    let disqualify_res =
        |a: AddressId, result: &mut [Option<hirsel_core_ir::native_layout::OkResult>]| {
            if let Some(h) = res_raw[a.index()].home() {
                result[h] = None;
            }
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
        disqualify_res(address, &mut result);
    }
    for fill in fills.iter().flatten() {
        disqualify(fill.store, &mut scalar, &mut carrier);
        disqualify_res(fill.store, &mut result);
        if let c::fills::FillAccess::Carrier { address } = fill.access {
            disqualify(address, &mut scalar, &mut carrier);
            disqualify_res(address, &mut result);
        }
    }

    let mut result_copy_deps: Vec<(usize, usize)> = Vec::new();
    for (idx, inst) in body.insts.iter().enumerate() {
        if returns.omitted.get(idx) == Some(&true) {
            continue;
        }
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
                result: out,
                address,
                mode,
            } => {
                let res_ty = ty(body.values[out.index()]);
                match raw[address.index()] {
                    RawRoot::Direct(s) => {
                        carrier[s.index()] = false;
                        if let PlaceTy::Value(slot_t) = body.slots[s.index()] {
                            if !matches!(mode, c::ReadMode::Bits | c::ReadMode::Take)
                                || !compatible(slot_t, body.values[out.index()])
                            {
                                scalar[s.index()] = false;
                            }
                        } else {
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
                match res_raw[address.index()] {
                    ResultRoot::OkField(h, _, field_ty) => {
                        if !matches!(mode, c::ReadMode::Bits | c::ReadMode::Take)
                            || res_ty != ty(field_ty)
                        {
                            result[h] = None;
                        }
                    }
                    ResultRoot::Cold(h) => result_needs_cold[h] = true,
                    ResultRoot::Direct(h, _)
                    | ResultRoot::OkContainer(h, _, _)
                    | ResultRoot::Bad(h) => result[h] = None,
                    ResultRoot::None => {}
                }
            }
            Inst::Store { address, value } => {
                let val_ty = ty(body.values[value.index()]);
                match raw[address.index()] {
                    RawRoot::Direct(s) => {
                        carrier[s.index()] = false;
                        if let PlaceTy::Value(slot_t) = body.slots[s.index()] {
                            if !compatible(slot_t, body.values[value.index()]) {
                                scalar[s.index()] = false;
                            }
                        } else {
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
                match res_raw[address.index()] {
                    ResultRoot::OkField(h, _, field_ty) => {
                        if val_ty != ty(field_ty) {
                            result[h] = None;
                        }
                    }
                    ResultRoot::Cold(h) => result_needs_cold[h] = true,
                    ResultRoot::Direct(h, _)
                    | ResultRoot::OkContainer(h, _, _)
                    | ResultRoot::Bad(h) => result[h] = None,
                    ResultRoot::None => {}
                }
            }
            Inst::Carrier { to, kind } => {
                disqualify_res(to, &mut result);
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
                    c::CarrierKind::Slice { from, .. } => {
                        disqualify_res(from, &mut result);
                        match raw[from.index()] {
                            RawRoot::Direct(s) => {
                                scalar[s.index()] = false;
                                if c::carrier_edge(&input.types, body.addresses[from.index()].ty)
                                    .is_none()
                                {
                                    carrier[s.index()] = false;
                                }
                            }
                            _ => disqualify(from, &mut scalar, &mut carrier),
                        }
                    }
                    c::CarrierKind::Column { from, .. }
                    | c::CarrierKind::MapGroups { from }
                    | c::CarrierKind::LocatorWindow { from }
                    | c::CarrierKind::FrozenView { from } => {
                        disqualify_res(from, &mut result);
                        match raw[from.index()] {
                            RawRoot::Direct(s) => scalar[s.index()] = false,
                            _ => disqualify(from, &mut scalar, &mut carrier),
                        }
                    }
                    c::CarrierKind::Frame { storage, .. } => {
                        disqualify(storage, &mut scalar, &mut carrier);
                        disqualify_res(storage, &mut result);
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
                    disqualify_res(addr, &mut result);
                }
                let args = site.args.get(&body.pools.args).unwrap();
                let Some(call_sig) = (!matches!(site.callee, Callee::Runtime(_)))
                    .then(|| input.signatures.get(site.signature.index()))
                    .flatten()
                else {
                    for arg in args {
                        if let Arg::Address(a) = *arg {
                            disqualify(a, &mut scalar, &mut carrier);
                            disqualify_res(a, &mut result);
                        }
                    }
                    continue;
                };
                let mut rest = args;
                if call_sig.dest.is_some()
                    && let Some(&Arg::Address(a)) = args.first()
                {
                    disqualify(a, &mut scalar, &mut carrier);
                    match res_raw[a.index()] {
                        ResultRoot::Direct(h, _) => {
                            let ok_match = matches!(site.callee, Callee::Direct(callee_id)
                            if private[callee_id.index()].as_ref().is_some_and(|(sig, _)| {
                                sig.ok.is_some_and(|callee_ok| {
                                    result[h].is_some_and(|home_ok| {
                                        callee_ok.ok.size == home_ok.ok.size
                                            && callee_ok.ok.fields() == home_ok.ok.fields()
                                            && callee_ok.case == home_ok.case
                                    })
                                })
                            }));
                            if ok_match {
                                if let Callee::Direct(callee_id) = site.callee
                                    && private[callee_id.index()]
                                        .as_ref()
                                        .is_some_and(|(sig, _)| sig.cold_result().is_some())
                                {
                                    result_needs_cold[h] = true;
                                }
                            } else {
                                result[h] = None;
                            }
                        }
                        _ => disqualify_res(a, &mut result),
                    }
                    rest = &args[1..];
                }
                for (arg, param) in rest.iter().zip(&call_sig.params) {
                    if let Arg::Address(a) = *arg {
                        disqualify(a, &mut scalar, &mut carrier);
                        match res_raw[a.index()] {
                            ResultRoot::Cold(h)
                                if matches!(
                                    param,
                                    Param::Address {
                                        loan: Loan::View,
                                        ..
                                    }
                                ) =>
                            {
                                result_needs_cold[h] = true;
                            }
                            _ => disqualify_res(a, &mut result),
                        }
                    }
                }
                for arg in rest.iter().skip(call_sig.params.len()) {
                    if let Arg::Address(a) = *arg {
                        disqualify(a, &mut scalar, &mut carrier);
                        disqualify_res(a, &mut result);
                    }
                }
            }
            Inst::Alloc { place, .. } => {
                if let AllocPlace::LentFrame(a) = place {
                    disqualify(a, &mut scalar, &mut carrier);
                    disqualify_res(a, &mut result);
                }
            }
            Inst::Case { address, .. } => {
                disqualify(address, &mut scalar, &mut carrier);
                if !matches!(
                    res_raw[address.index()],
                    ResultRoot::None | ResultRoot::Direct(_, _)
                ) {
                    disqualify_res(address, &mut result);
                }
            }
            Inst::SetCase { address, case } => {
                disqualify(address, &mut scalar, &mut carrier);
                match res_raw[address.index()] {
                    ResultRoot::Direct(h, _) => {
                        if result[h].is_some_and(|ok| case != ok.case) {
                            result_needs_cold[h] = true;
                        }
                    }
                    ResultRoot::None => {}
                    _ => disqualify_res(address, &mut result),
                }
            }
            Inst::Pointer {
                result: ptr_val,
                address,
            } => {
                disqualify(address, &mut scalar, &mut carrier);
                if !(addr_pointers[ptr_val.index()].is_some()
                    && matches!(res_raw[address.index()], ResultRoot::Direct(_, _)))
                {
                    disqualify_res(address, &mut result);
                }
            }
            Inst::FrameAdmit {
                storage: address, ..
            }
            | Inst::FrameActive {
                storage: address, ..
            }
            | Inst::FrameRefund { storage: address }
            | Inst::Grow {
                carrier: address, ..
            }
            | Inst::Drop { address, .. }
            | Inst::PromoteFrame { carrier: address }
            | Inst::PutLanes { to: address, .. }
            | Inst::Closure { to: address, .. }
            | Inst::SeqTruncate {
                carrier: address, ..
            } => {
                disqualify(address, &mut scalar, &mut carrier);
                disqualify_res(address, &mut result);
            }
            Inst::Copy { to, from, len, .. } | Inst::Move { to, from, len } => {
                disqualify(to, &mut scalar, &mut carrier);
                disqualify(from, &mut scalar, &mut carrier);
                let whole_same = len == CopyLen::Whole
                    && body.addresses[to.index()].ty == body.addresses[from.index()].ty;
                match (res_raw[to.index()], res_raw[from.index()]) {
                    (ResultRoot::None, ResultRoot::None) => {}
                    (ResultRoot::Direct(to_h, _), ResultRoot::Direct(from_h, _)) if whole_same => {
                        result_needs_cold[to_h] = true;
                        result_needs_cold[from_h] = true;
                        result_copy_deps.push((to_h, from_h));
                    }
                    (ResultRoot::None, ResultRoot::Direct(from_h, _)) if whole_same => {
                        result_needs_cold[from_h] = true;
                    }
                    (ResultRoot::Cold(to_h), ResultRoot::None) => {
                        result_needs_cold[to_h] = true;
                    }
                    (ResultRoot::None, ResultRoot::Cold(from_h)) => {
                        result_needs_cold[from_h] = true;
                    }
                    (ResultRoot::Cold(to_h), ResultRoot::Cold(from_h)) => {
                        result_needs_cold[to_h] = true;
                        result_needs_cold[from_h] = true;
                    }
                    _ => {
                        disqualify_res(to, &mut result);
                        disqualify_res(from, &mut result);
                    }
                }
            }
            Inst::SeqPush {
                carrier: to, from, ..
            }
            | Inst::SeqPop {
                carrier: to,
                to: from,
            }
            | Inst::Exchange { a: to, b: from } => {
                disqualify(to, &mut scalar, &mut carrier);
                disqualify(from, &mut scalar, &mut carrier);
                disqualify_res(to, &mut result);
                disqualify_res(from, &mut result);
            }
        }
    }

    for term in &body.terminators {
        if let Terminator::Raise { cause, .. } = term {
            cause.addresses().for_each(|a| {
                disqualify(a, &mut scalar, &mut carrier);
                disqualify_res(a, &mut result);
            });
        }
    }

    loop {
        let mut changed = false;
        for &(to_h, from_h) in &result_copy_deps {
            if result[to_h].is_some() && result[from_h].is_none() {
                result[to_h] = None;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }

    let addresses: Vec<Option<PromotedAddress>> = raw
        .into_iter()
        .zip(res_raw)
        .map(|(r, rr)| match r {
            RawRoot::Direct(s) if scalar[s.index()] => Some(PromotedAddress::ScalarSlot(s)),
            RawRoot::Direct(s) if carrier[s.index()] => Some(PromotedAddress::CarrierSlot(s)),
            RawRoot::SeqWord(s, w) if carrier[s.index()] => {
                Some(PromotedAddress::CarrierWord(s, w))
            }
            RawRoot::Deref(s) if carrier[s.index()] => Some(PromotedAddress::CarrierDeref(s)),
            _ => match rr {
                ResultRoot::Direct(h, _) if result[h].is_some() => {
                    Some(PromotedAddress::ResultDirect(h))
                }
                ResultRoot::OkContainer(h, _, _) if result[h].is_some() => {
                    Some(PromotedAddress::ResultOkContainer(h))
                }
                ResultRoot::OkField(h, k, _) if result[h].is_some() => {
                    Some(PromotedAddress::ResultOkField(h, k))
                }
                _ => None,
            },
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
        result,
        result_needs_cold,
        addresses,
        invariant_params,
    }
}
