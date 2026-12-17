use super::*;
mod carrier;
mod inst;

use cranelift_codegen::ir::{BlockArg, StackSlotData, StackSlotKind, Value, condcodes::IntCC};
#[derive(Clone, Copy)]
pub(super) struct Address {
    pub base: Value,
    pub offset: i32,
}
impl From<Value> for Address {
    fn from(base: Value) -> Self {
        Self { base, offset: 0 }
    }
}
enum AddressValue {
    Direct(Address),
    Snapshot(cranelift_frontend::Variable),
}

pub(super) struct PendingRaise {
    pub kind: u8,
    pub target: Option<BlockId>,
    pub anchor: Option<Anchor>,
    pub srcloc: ir::SourceLoc,
    pub block: ir::Block,
}

pub(super) struct Function<'a, 'b, 'c> {
    pub b: FunctionBuilder<'a>,
    pub object: &'b mut ObjectModule,
    pub body: &'c Body,
    pub input: &'c c::Module,
    pub failures: &'c c::failure::Failures,
    pub instance: &'c InstanceKey,
    pub layouts: &'c [hirsel_core_layout::RecipeRow],
    pub values: Vec<Value>,
    pub high: Vec<Value>,
    addresses: Vec<AddressValue>,
    pub blocks: Vec<ir::Block>,
    pub slots: Vec<place::SlotHome>,
    pub(super) promoted_addresses: Vec<Option<super::slots::PromotedAddress>>,
    pub(super) invariant_params: Vec<bool>,
    pub(super) hash_state: Option<super::tasks::HashStateCache>,
    pub(super) regions: super::alias::Regions,
    pub frame_obligations: std::collections::HashMap<AddressId, ir::StackSlot>,
    pub functions: &'c [cranelift_module::FuncId],
    pub statics: &'c [cranelift_module::DataId],
    pub descriptors: &'c [Option<cranelift_module::DataId>],
    pub signatures: &'c [abi::Signature],
    private: &'c [Option<(abi::Signature, cranelift_module::FuncId)>],
    pub pack_signatures: &'c [Option<abi::Signature>],
    pub glues: &'c drop::Glues,
    pub task_entries: &'c task_entry::Glues,
    pub caller_site: Value,
    pub caller_site_owner: Value,
    pub anchor: Option<Anchor>,
    pub srcloc: ir::SourceLoc,
    pub site_symbols:
        &'c std::cell::RefCell<std::collections::HashMap<ItemId, cranelift_module::DataId>>,
    pub site_constants: &'c std::cell::RefCell<sites::Constants>,
    pub debug: bool,
    pub signature: &'c abi::Signature,
    result_storage: Option<Value>,
    context: abi::Context,
    record_dest: Option<Value>,
    pub dest_result: Option<place::ResultHome>,
    pub constants: &'c [Option<u64>],
    pub safe_arith: Vec<bool>,
    pub core_signature: &'c c::Signature,
    pub raise_blocks: Vec<PendingRaise>,
    /// Which `address` bases are compared with null (FAIL-15 `Null`).
    pub null_guard: hirsel_core_ir::null_guard::NullGuard,
    pub null_stop: Option<ir::Block>,
    pub raise_lookup: std::collections::HashMap<(u8, Option<BlockId>, Option<Anchor>), ir::Block>,
    pub site_reference: Option<ir::GlobalValue>,
    pub checks: super::failure::Checks,
    pub refill: Option<cranelift_module::FuncId>,
    pub cause_owner_reference: Option<ir::GlobalValue>,
    pub propagation: Option<ir::Block>,
    pub(super) window: Option<component::window::Window>,
    pub calls: calls::Calls<'c>,
    pub testing: bool,
    pub empty_bounds: &'c c::byte_scopes::NativeRows,
    pub scope_omitted: Option<cranelift_frontend::Variable>,
    pub contain: super::contain::State,
    pub observe_charge: bool,
    pub(super) law: Option<c::law::Hooks>,
    pub(super) coverage: Option<super::coverage::Flags>,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn emit(
    object: &mut ObjectModule,
    mut b: FunctionBuilder<'_>,
    id: FuncId,
    signature: &abi::Signature,
    tables: &super::Tables<'_>,
    coverage: Option<&super::coverage::Record>,
    empty_bounds: &c::byte_scopes::NativeRows,
    window: Option<component::window::Setup<'_>>,
) -> Result<()> {
    let function = &tables.input.functions[id.index()];
    let body = function.body.as_ref().unwrap();
    let (input, layouts, signatures, functions, statics) = (
        tables.input,
        tables.layouts,
        tables.signatures,
        tables.functions,
        tables.statics,
    );
    // Refuse untrusted calls before populating reusable builder state.
    let plan = paired_work::plan(
        input,
        body,
        &tables.failures.constants[id.index()],
        tables.component,
    )
    .map_err(error)?;
    let cold = super::cfg::cold_blocks(body);
    let blocks = {
        let blocks: Vec<_> = body.blocks.iter().map(|_| b.create_block()).collect();
        for (i, &is_cold) in cold.iter().enumerate() {
            if is_cold {
                b.set_cold_block(blocks[i]);
            }
        }
        b.append_block_params_for_function_params(blocks[0]);
        for (i, block) in body.blocks.iter().enumerate().skip(1) {
            for v in block.params.get(&body.pools.values).unwrap() {
                let t = body.values[v.index()];
                b.append_block_param(blocks[i], super::float_simd::ssa_type(t));
                if simd::two_halves(t) {
                    b.append_block_param(blocks[i], super::float_simd::ssa_type(t));
                }
            }
        }
        blocks
    };
    let bind_non_entry_params = |b: &FunctionBuilder<'_>,
                                 blocks: &[ir::Block],
                                 values: &mut [Value],
                                 high: &mut [Value]| {
        for (i, block) in body.blocks.iter().enumerate().skip(1) {
            let mut physical = b.block_params(blocks[i]).iter().copied();
            for &id in block.params.get(&body.pools.values).unwrap() {
                values[id.index()] = physical.next().unwrap();
                if simd::two_halves(body.values[id.index()]) {
                    high[id.index()] = physical.next().unwrap();
                }
            }
        }
    };
    let (order, cyclic) = cfg::order(body);
    let constants = &tables.failures.constants[id.index()];
    let core_signature = &input.signatures[function.signature.index()];
    let mut returns = if let Some(t) = core_signature.dest
        && body.slots.contains(&PlaceTy::Declared(t))
    {
        let (size, _) = super::place::storage(input, layouts, PlaceTy::Declared(t))?;
        c::extent::ReturnSlots::new(body, &input.signatures, t, size, constants, &order)
    } else {
        Default::default()
    };
    returns.coalesce_moves(input, layouts, body, constants);
    let fills = c::fills::fills(input, body);
    let repeat_fills = super::storage::repeat_fills(input, layouts, body, constants);
    let slot_plan = super::slots::analyze(
        input,
        layouts,
        tables.call_layouts,
        tables.private,
        signature,
        core_signature,
        body,
        &returns,
        &fills,
    );
    let law = c::law::Hooks::pick(input, function, body, layouts);
    let entry = blocks[0];
    let missing = Value::from_u32(0);
    let mut values = vec![missing; body.values.len()];
    let mut high = if function.versioned {
        vec![missing; body.values.len()]
    } else {
        Vec::new()
    };
    bind_non_entry_params(&b, &blocks, &mut values, &mut high);
    let mut definitions = vec![0u32; body.addresses.len()];
    let mut defined_in = vec![usize::MAX; body.addresses.len()];
    for (block, row) in body.blocks.iter().enumerate() {
        for inst in row.insts.get(&body.insts).unwrap() {
            if let Inst::Address { address, .. } = *inst {
                definitions[address.index()] += 1;
                defined_in[address.index()] = block;
            }
        }
    }
    for (block, row) in body.blocks.iter().enumerate() {
        let mut used = |address: AddressId| {
            let definition = defined_in[address.index()];
            if definition != 0 && definition != block {
                definitions[address.index()] = 2;
            }
        };
        for inst in row.insts.get(&body.insts).unwrap() {
            match *inst {
                Inst::Address { address, .. } => {
                    if let AddressBase::Address(parent) = body.addresses[address.index()].base {
                        used(parent);
                    }
                }
                Inst::Read { address, .. }
                | Inst::Store { address, .. }
                | Inst::PutLanes { to: address, .. }
                | Inst::Pointer { address, .. }
                | Inst::Case { address, .. }
                | Inst::SetCase { address, .. }
                | Inst::Drop { address, .. }
                | Inst::Closure { to: address, .. }
                | Inst::Grow {
                    carrier: address, ..
                }
                | Inst::Alloc {
                    place: AllocPlace::LentFrame(address),
                    ..
                } => used(address),
                Inst::Carrier { to, kind } => {
                    used(to);
                    match kind {
                        c::CarrierKind::Slice { from, .. }
                        | c::CarrierKind::Column { from, .. }
                        | c::CarrierKind::MapGroups { from }
                        | c::CarrierKind::LocatorWindow { from }
                        | c::CarrierKind::FrozenView { from } => used(from),
                        c::CarrierKind::Frame { storage, .. } => used(storage),
                        _ => {}
                    }
                }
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
                    used(to);
                    used(from);
                }
                Inst::SeqTruncate { carrier, .. } => used(carrier),
                Inst::Call { call } => {
                    let site = &body.calls[call.index()];
                    if let Callee::Closure(addr) = site.callee {
                        used(addr);
                    }
                    for arg in site.args.get(&body.pools.args).unwrap() {
                        if let Arg::Address(address) = *arg {
                            used(address);
                        }
                    }
                }
                _ => {}
            }
        }
        if let Terminator::Raise { cause, .. } = body.terminators[block] {
            cause.addresses().for_each(&mut used);
        }
    }
    for fill in fills.iter().flatten() {
        definitions[fill.store.index()] = 2;
    }
    let addresses: Vec<AddressValue> = definitions
        .into_iter()
        .enumerate()
        .map(|(i, n)| {
            let skip = matches!(
                slot_plan.addresses[i],
                Some(
                    super::slots::PromotedAddress::ScalarSlot(_)
                        | super::slots::PromotedAddress::CarrierSlot(_)
                        | super::slots::PromotedAddress::CarrierWord(_, _)
                        | super::slots::PromotedAddress::ResultDirect(_)
                        | super::slots::PromotedAddress::ResultOkContainer(_)
                        | super::slots::PromotedAddress::ResultOkField(_, _)
                )
            );
            if n > 1 && !skip {
                AddressValue::Snapshot(b.declare_var(types::I64))
            } else {
                AddressValue::Direct(Value::from_u32(0).into())
            }
        })
        .collect();
    b.switch_to_block(entry);
    let zero_addr = b.ins().iconst(types::I64, 0);
    for addr in &addresses {
        if let AddressValue::Snapshot(var) = *addr {
            b.def_var(var, zero_addr);
        }
    }
    let mut frame_obligations = std::collections::HashMap::new();
    for address in body.frame_obligations() {
        let obligation =
            b.create_sized_stack_slot(StackSlotData::new(StackSlotKind::ExplicitSlot, 16, 3));
        let inactive = b.ins().iconst(types::I8, 0);
        b.ins().stack_store(types::I64, inactive, obligation, 8);
        frame_obligations.insert(address, obligation);
    }
    let mut params = b.block_params(entry).to_vec();
    let context = if tables.private[id.index()].is_none() {
        let ctx = params.remove(tables.c_abi.context_argument(signature.indirect).operand);
        if abi::scalar_leaf(body) {
            abi::Context::Argument(ctx)
        } else {
            abi::Context::Saved(abi::install_context(&mut b, ctx))
        }
    } else {
        abi::Context::Pinned
    };
    let result_storage = signature.indirect.then(|| params[0]);
    let caller_site = if signature.caller_site {
        *params.last().unwrap()
    } else {
        b.ins().iconst(types::I64, 0)
    };
    let track_owner = input.track_pack_owners
        && c::source::inherits_site(&input.instances[function.instance.index()]);
    let caller_site_owner = if track_owner {
        let context = context.get(&mut b);
        sites::caller_site_owner(&mut b, true, context)
    } else {
        b.ins().iconst(types::I64, 0)
    };
    let record_dest = signature
        .record
        .map(|record| abi::record_place(&mut b, record, signature.ok.map_or(8, |ok| ok.align)));
    let mut physical = params[usize::from(signature.indirect)..].iter().copied();
    let mut logical = body.blocks[0]
        .params
        .get(&body.pools.values)
        .unwrap()
        .iter();
    if signature.pack_export {
        let result_place = physical.next().unwrap();
        if signature.dest {
            values[logical.next().unwrap().index()] = result_place;
        }
    } else if signature.dest || signature.record.is_some() {
        values[logical.next().unwrap().index()] =
            record_dest.unwrap_or_else(|| physical.next().unwrap());
    }
    for (&id, record) in logical.zip(&signature.param_records) {
        values[id.index()] = if let Some(record) = *record {
            let mut incoming = [Value::from_u32(0); 2];
            for value in &mut incoming[..record.fields().len()] {
                *value = physical.next().unwrap();
            }
            let place = abi::record_place(&mut b, record, 8);
            abi::store_record(&mut b, record, place, &incoming);
            place
        } else {
            let low = physical.next().unwrap();
            if simd::two_halves(body.values[id.index()]) {
                high[id.index()] = physical.next().unwrap();
            }
            let t = body.values[id.index()];
            let native = super::float_simd::ssa_type(t);
            if simd::two_halves(t) {
                high[id.index()] = super::float_simd::reinterpret(&mut b, native, high[id.index()]);
            }
            super::float_simd::reinterpret(&mut b, native, low)
        };
    }
    let make_result_home = |b: &mut FunctionBuilder<'_>,
                            ok: hirsel_core_ir::native_layout::OkResult,
                            cold: place::ResultCold| {
        let tag = b.declare_var(types::I32);
        let zero_tag = b.ins().iconst(types::I32, 0);
        b.def_var(tag, zero_tag);
        let mut fields = [None; 2];
        for (k, &(_, ft)) in ok.ok.fields().iter().enumerate() {
            let clif_ty = ty(ft);
            let var = b.declare_var(clif_ty);
            let zero = match clif_ty {
                types::F32 => b.ins().f32const(0.0),
                types::F64 => b.ins().f64const(0.0),
                _ => b.ins().iconst(clif_ty, 0),
            };
            b.def_var(var, zero);
            fields[k] = Some(var);
        }
        place::ResultHome {
            ok,
            tag,
            fields,
            cold,
        }
    };
    let dest_result = slot_plan.result[body.slots.len()].map(|ok| {
        let dest = body.blocks[0].params.get(&body.pools.values).unwrap()[0];
        make_result_home(&mut b, ok, place::ResultCold::Addr(values[dest.index()]))
    });
    let mut slots = Vec::with_capacity(body.slots.len());
    for (i, &s) in body.slots.iter().enumerate() {
        if returns.slots.get(i) == Some(&true) {
            if let Some(home) = dest_result {
                slots.push(place::SlotHome::ResultVars(home));
            } else {
                let dest = body.blocks[0].params.get(&body.pools.values).unwrap()[0];
                slots.push(place::SlotHome::Address(values[dest.index()]));
            }
            continue;
        }
        if returns.home(i) != i {
            slots.push(place::SlotHome::Address(zero_addr));
            continue;
        }
        if let Some(ok) = slot_plan.result[i] {
            let cold = if slot_plan.result_needs_cold[i] {
                match place::local_home(&mut b, ok.ok.size, ok.align)? {
                    place::SlotHome::Stack(slot) => place::ResultCold::Stack(slot),
                    place::SlotHome::Address(v) => place::ResultCold::Addr(v),
                    _ => unreachable!("result cold storage"),
                }
            } else {
                place::ResultCold::None
            };
            slots.push(place::SlotHome::ResultVars(make_result_home(
                &mut b, ok, cold,
            )));
            continue;
        }
        if slot_plan.scalar[i] {
            let PlaceTy::Value(t) = s else {
                unreachable!("scalar promoted slot");
            };
            let native = float_simd::ssa_type(t);
            let lane = match native.lane_type() {
                types::F32 => b.ins().f32const(0.0),
                types::F64 => b.ins().f64const(0.0),
                ty => b.ins().iconst(ty, 0),
            };
            let zero = if native.is_vector() {
                b.ins().splat(native, lane)
            } else {
                lane
            };
            let mut declare = || {
                let var = b.declare_var(native);
                b.def_var(var, zero);
                var
            };
            slots.push(place::SlotHome::ScalarVar(
                declare(),
                simd::two_halves(t).then(declare),
            ));
            continue;
        }
        if slot_plan.carrier[i] {
            let vars = [0, 1, 2].map(|_| {
                let var = b.declare_var(types::I64);
                b.def_var(var, zero_addr);
                var
            });
            slots.push(place::SlotHome::CarrierVars(vars));
            continue;
        }
        let (size, align) = super::place::storage(input, layouts, s)?;
        slots.push(place::local_home(&mut b, size, align)?);
    }
    for i in 0..slots.len() {
        let home = returns.home(i);
        if home != i {
            slots[i] = match slots[home] {
                place::SlotHome::Stack(slot) => place::SlotHome::Stack(slot),
                place::SlotHome::ResultVars(r) => place::SlotHome::ResultVars(r),
                _ => unreachable!("a shared aggregate has a stack or result home"),
            };
        }
    }
    let safe_arith = super::ranges::safe_arithmetic(body, constants, &order);
    let coverage = coverage.map(|record| super::coverage::Flags::new(record, object, b.func));
    let scope_omitted = (!empty_bounds.is_empty()).then(|| b.declare_var(types::I8));
    let mut f = Function {
        window: window.map(|(plan, ids)| plan.begin(&mut b, ids)),
        refill: super::memory::refill(object, tables, body, cyclic)?,
        checks: Default::default(),
        b,
        object,
        body,
        input,
        failures: tables.failures,
        instance: &input.instances[function.instance.index()],
        layouts,
        values,
        high,
        addresses,
        blocks,
        slots,
        promoted_addresses: slot_plan.addresses,
        invariant_params: slot_plan.invariant_params,
        hash_state: None,
        regions: Default::default(),
        context,
        frame_obligations,
        functions,
        statics,
        descriptors: tables.descriptors,
        signatures,
        private: tables.private,
        pack_signatures: tables.pack_signatures,
        caller_site,
        caller_site_owner,
        anchor: None,
        srcloc: ir::SourceLoc::default(),
        site_symbols: &tables.site_symbols,
        site_constants: &tables.site_constants,
        debug: tables.debug,
        glues: tables.glues,
        task_entries: tables.task_entries,
        signature,
        result_storage,
        record_dest,
        dest_result,
        constants,
        safe_arith,
        core_signature,
        raise_blocks: Vec::with_capacity(4),
        null_guard: hirsel_core_ir::null_guard::NullGuard::new(input, body, core_signature),
        null_stop: None,
        raise_lookup: Default::default(),
        site_reference: None,
        cause_owner_reference: None,
        propagation: None,
        testing: tables.test_admissions,
        empty_bounds,
        scope_omitted,
        contain: super::contain::State::new(body, empty_bounds),
        observe_charge: tables.observe_charge,
        law,
        calls: calls::Calls::new(
            tables,
            body.edges
                .iter()
                .map(|e| e.args.len as usize)
                .max()
                .unwrap_or(0),
        ),
        coverage,
    };
    f.set_flag(0, None);
    f.open_leave_credit();
    f.emit_blocks(plan, &order, &fills, &repeat_fills, &returns)?;
    f.emit_failure_blocks()?;
    f.b.seal_all_blocks();
    f.b.finalize(f.object.target_config());
    Ok(())
}

impl Function<'_, '_, '_> {
    fn preserves_hash_state(&self, inst: &Inst) -> bool {
        match *inst {
            Inst::Const { .. }
            | Inst::ReadStatic { .. }
            | Inst::FunctionRef { .. }
            | Inst::DescriptorRef { .. }
            | Inst::CompactWidth { .. }
            | Inst::LayoutConst { .. }
            | Inst::Compare { .. }
            | Inst::Pointer { .. }
            | Inst::Read { .. }
            | Inst::Simd { .. }
            | Inst::SimdTernary { .. }
            | Inst::SimdShuffle { .. }
            | Inst::SimdExtract { .. }
            | Inst::BuiltinUse { .. }
            | Inst::LoopIteration
            | Inst::Prefetch { .. } => true,
            Inst::Address { fail, .. } | Inst::Unary { fail, .. } | Inst::Binary { fail, .. } => {
                fail.is_none()
            }
            Inst::IntArith { flag, .. } => flag.is_none(),
            Inst::Call { call } => matches!(
                self.body.calls[call.index()].callee,
                Callee::Runtime(
                    RtOp::MapHashStart
                        | RtOp::MapStrongStart
                        | RtOp::MapHashAddWord
                        | RtOp::MapHashFinish
                )
            ),
            _ => false,
        }
    }

    fn emit_blocks(
        &mut self,
        (pairs, repeats, words): (paired_work::Pairs, paired_work::Repeats, u64),
        order: &[usize],
        fills: &[Option<c::fills::Fill>],
        repeat_fills: &[Option<super::storage::RepeatFill>],
        returns: &c::extent::ReturnSlots,
    ) -> Result<()> {
        let body = self.body;
        let cursor = (words != 0).then(|| self.own_slot((words * 8) as u32));
        let combine_steps = !self.calls.component
            && self.object.isa().flags().opt_level() == settings::OptLevel::Speed;
        let mut uses = None;
        let mut paid = std::collections::BTreeMap::new();
        let inline = !self.testing
            && !self.observe_charge
            && self.law.is_none()
            && self.input.law_reach.is_none()
            && self.coverage.is_none();
        for &i in order {
            let block = &body.blocks[i];
            if i != 0 {
                self.b.switch_to_block(self.blocks[i]);
            }
            self.checks.clear();
            self.hash_state = None;
            self.law_enter(i)?;
            let fill = fills
                .get(i)
                .copied()
                .flatten()
                .filter(|_| !repeats.latches.contains_key(&i));
            let repeat_fill = if fill.is_none() {
                // A fixed repeat within one COPY quantum always fits the
                // first offer. Settle it after the existing inline stores.
                repeat_fills.get(i).copied().flatten().filter(|f| {
                    !repeats.latches.contains_key(&i)
                        || f.bound_val.saturating_mul(f.stride)
                            <= hirsel_core_ids::work_steps::table::COPY.quantum()
                })
            } else {
                None
            };
            let original_index = if let Some(fill) = fill {
                let store = block
                    .insts
                    .get(&body.insts)
                    .unwrap()
                    .iter()
                    .position(|inst| matches!(inst, Inst::Store { address, .. } if *address == fill.store))
                    .unwrap();
                let index = block.insts.start as usize + store;
                self.at_anchor(
                    body.inst_anchors.get(index).copied().flatten(),
                    index as u32 + 1,
                );
                Some(self.bulk_fill(fill)?)
            } else if let Some(fill) = repeat_fill {
                let store = block
                    .insts
                    .get(&body.insts)
                    .unwrap()
                    .iter()
                    .position(|inst| matches!(inst, Inst::Store { address, .. } if *address == fill.address))
                    .unwrap();
                let index = block.insts.start as usize + store;
                self.at_anchor(
                    body.inst_anchors.get(index).copied().flatten(),
                    index as u32 + 1,
                );
                Some(self.bulk_repeat_fill(fill)?)
            } else {
                None
            };
            let rows = block.insts.get(&body.insts).unwrap();
            let mut next = 0;
            while next < rows.len() {
                let offset = next;
                next += 1;
                let inst = &rows[offset];
                let index = block.insts.start as usize + offset;
                self.at_anchor(
                    body.inst_anchors.get(index).copied().flatten(),
                    index as u32 + 1,
                );
                self.contain.row = index;
                if returns.omitted.get(index) == Some(&true) {
                    continue;
                }
                if matches!((fill, inst), (Some(fill), Inst::Store { address, .. }) if fill.store == *address)
                {
                    continue;
                }
                if matches!(
                    (repeat_fill, inst),
                    (
                        Some(fill),
                        Inst::Address { address, .. } | Inst::Store { address, .. }
                    ) if fill.address == *address
                ) {
                    continue;
                }
                if !self.preserves_hash_state(inst) {
                    self.flush_hash_state();
                }
                if let Some(repeat) = repeats.starts.get(&index)
                    && let Inst::Call { call } = *inst
                {
                    let fast = inline.then_some(*repeat);
                    if let Some(room) =
                        self.begin_repeat(&body.calls[call.index()], cursor.unwrap(), fast)?
                    {
                        paid.insert(index, room);
                    }
                } else if let Some(pair) = pairs.get(&index) {
                    self.emit_pair(pair, inst.fail(body), cursor)?;
                } else if offset == 0
                    || !pairs
                        .get(&(index - 1))
                        .is_some_and(paired_work::Pair::consumes_next)
                {
                    if self.window.is_some() && self.window_row(index, inst)? {
                        continue;
                    }
                    if combine_steps && let Inst::Step { fail } = *inst {
                        next = offset + self.step_run(index, &rows[offset..], fail, &mut uses)?;
                    } else {
                        self.instruction(inst)?;
                    }
                }
            }
            if let (Some(fill), Some(index)) = (fill, original_index) {
                self.set(fill.index, index);
            } else if let (Some(fill), Some(index)) = (repeat_fill, original_index) {
                self.set(fill.index, index);
            }
            self.flush_hash_state();
            if let Some(&repeat) = repeats.latches.get(&i)
                && !inline
            {
                self.advance_repeat(repeat, cursor.unwrap())?;
            }
            self.at_anchor(block.anchor, body.insts.len() as u32 + i as u32 + 1);
            match &body.terminators[i] {
                Terminator::Return(range) => {
                    if !body.parked_returns.contains(&BlockId(i as u32)) {
                        self.law_leave(true)?;
                    }
                    let mut results = std::mem::take(&mut self.calls.results);
                    results.clear();
                    if let Some(ok) = self.signature.cold_result() {
                        let ok_block = self.b.create_block();
                        let other_block = self.b.create_block();
                        self.b.set_cold_block(other_block);
                        if let Some(home) = self.dest_result {
                            let tag = self.b.use_var(home.tag);
                            let is_ok =
                                self.b
                                    .ins()
                                    .icmp_imm_s(IntCC::Equal, tag, i64::from(ok.case));
                            self.b.ins().brif(is_ok, ok_block, &[], other_block, &[]);
                            self.b.switch_to_block(ok_block);
                            for k in 0..ok.ok.fields().len() {
                                results.push(self.b.use_var(home.fields[k].unwrap()));
                            }
                            results.push(
                                self.b
                                    .ins()
                                    .iconst(types::I8, i64::from(c::native_layout::OUTCOME_OK)),
                            );
                            self.return_with_context(&results);
                        } else {
                            let dest = body.blocks[0].params.get(&body.pools.values).unwrap()[0];
                            let cold_dest = self.get(dest);
                            let tag = super::case::case_value(
                                &mut self.b,
                                &ok.tag,
                                cold_dest,
                                Self::program_mem_flags(),
                            );
                            let is_ok =
                                self.b
                                    .ins()
                                    .icmp_imm_s(IntCC::Equal, tag, i64::from(ok.case));
                            self.b.ins().brif(is_ok, ok_block, &[], other_block, &[]);
                            self.b.switch_to_block(ok_block);
                            abi::load_record(&mut self.b, ok.ok, cold_dest, &mut results);
                            results.push(
                                self.b
                                    .ins()
                                    .iconst(types::I8, i64::from(c::native_layout::OUTCOME_OK)),
                            );
                            self.return_with_context(&results);
                        }
                        self.b.switch_to_block(other_block);
                        results.clear();
                        for &(_, t) in ok.ok.fields() {
                            results.push(self.bits(t, 0));
                        }
                        results.push(
                            self.b
                                .ins()
                                .iconst(types::I8, i64::from(c::native_layout::OUTCOME_OTHER)),
                        );
                        self.return_with_context(&results);
                        self.calls.results = results;
                    } else {
                        for &v in range.get(&body.pools.values).unwrap() {
                            self.push_abi_parts(v, &mut results, true);
                        }
                        if let Some(record) = self.signature.record {
                            if body.parked_returns.contains(&BlockId(i as u32)) {
                                results
                                    .extend(record.fields().iter().map(|&(_, t)| self.bits(t, 0)));
                            } else {
                                abi::load_record(
                                    &mut self.b,
                                    record,
                                    self.record_dest.unwrap(),
                                    &mut results,
                                );
                            }
                        }
                        results.push(self.b.ins().iconst(types::I8, 0));
                        self.return_with_context(&results);
                        self.calls.results = results;
                    }
                }
                Terminator::Jump(e) => {
                    let mut args = std::mem::take(&mut self.calls.edges[0]);
                    let target = self.edge(*e, &mut args);
                    self.b.ins().jump(target, &args);
                    self.calls.edges[0] = args;
                }
                Terminator::Branch { condition, yes, no } => {
                    self.law_reach(i)?;
                    let cond = self.get(*condition);
                    if let Some(flag) = self.decision(i) {
                        self.set_flag(flag, Some(cond));
                    }
                    let mut ya = std::mem::take(&mut self.calls.edges[0]);
                    let mut na = std::mem::take(&mut self.calls.edges[1]);
                    let yes = self.edge(*yes, &mut ya);
                    let no = self.edge(*no, &mut na);
                    if let Some(row) = repeats.exits.get(&i).filter(|_| inline) {
                        debug_assert!(ya.is_empty());
                        self.finish_repeat(*row, cursor.unwrap(), paid[&row.row], cond, yes)?;
                        self.b.ins().jump(no, &na);
                    } else {
                        self.b.ins().brif(cond, yes, &ya, no, &na);
                    }
                    self.calls.edges = [ya, na];
                }
                Terminator::Switch {
                    value,
                    arms,
                    otherwise,
                } => {
                    let value = self.get(*value);
                    let width = self.b.func.dfg.value_type(value).bits();
                    let fits = |v: u64| width >= 64 || v >> width == 0;
                    let mut args = std::mem::take(&mut self.calls.edges[0]);
                    let flags = self.decision(i);
                    let arms = arms.get(&body.pools.arms).unwrap();
                    let mut switch = cranelift_frontend::Switch::new();
                    let mut entries = Vec::with_capacity(arms.len() + 1);
                    for (n, arm) in arms.iter().enumerate().filter(|(_, a)| fits(a.value)) {
                        let entry = self.b.create_block();
                        switch.set_entry(u128::from(arm.value), entry);
                        entries.push((n as u32, arm.edge, entry));
                    }
                    let other = self.b.create_block();
                    switch.emit(&mut self.b, value, other);
                    entries.push((arms.len() as u32, *otherwise, other));
                    for (n, edge, entry) in entries {
                        self.b.switch_to_block(entry);
                        if let Some(flag) = flags {
                            self.set_flag(flag + n, None);
                        }
                        let target = self.edge(edge, &mut args);
                        self.b.ins().jump(target, &args);
                    }
                    self.calls.edges[0] = args;
                }
                Terminator::Unreachable => {
                    self.b.ins().trap(ir::TrapCode::unwrap_user(1));
                }
                Terminator::Raise { cause, cleanup } => {
                    match cause {
                        RaiseCause::Unwrap(address) => self.record_unwrap(*address)?,
                        RaiseCause::Bounds => self.record_failure(1)?,
                        RaiseCause::Fail(address) => self.record_string(*address)?,
                        assert @ RaiseCause::Assert { .. } => self.record_assert(*assert)?,
                        RaiseCause::Capacity {
                            requested,
                            available,
                        } => {
                            let (requested, available) =
                                (self.get(*requested), self.get(*available));
                            self.record_capacity(requested, available)?
                        }
                    }
                    self.fail_to(*cleanup);
                }
                Terminator::Propagate => self.fail_to(None),
            }
        }
        Ok(())
    }

    pub(super) fn result_home(&self, home: usize) -> place::ResultHome {
        if home == self.slots.len() {
            self.dest_result.expect("promoted dest result")
        } else {
            let place::SlotHome::ResultVars(r) = self.slots[home] else {
                unreachable!("promoted result slot");
            };
            r
        }
    }

    pub(super) fn result_cold_value(&mut self, cold: place::ResultCold) -> Value {
        match cold {
            place::ResultCold::Stack(slot) => self.b.ins().stack_addr(types::I64, slot, 0),
            place::ResultCold::Addr(v) => v,
            place::ResultCold::None => unreachable!("cold storage for ok-only result"),
        }
    }

    pub(super) fn result_cold_addr(&mut self, home: usize) -> Value {
        let cold = self.result_home(home).cold;
        self.result_cold_value(cold)
    }

    pub(super) fn return_with_context(&mut self, results: &[Value]) {
        if let abi::Context::Saved(saved) = self.context {
            self.b.ins().set_pinned_reg(saved);
        }
        self.signature
            .return_(&mut self.b, results, self.result_storage);
    }

    pub fn ctx(&mut self) -> Value {
        self.context.get(&mut self.b)
    }

    pub fn get(&self, v: ValueId) -> Value {
        self.values[v.index()]
    }
    fn parts(&self, v: ValueId) -> impl Iterator<Item = Value> {
        let high = simd::two_halves(self.body.values[v.index()]).then(|| self.high[v.index()]);
        std::iter::once(self.get(v)).chain(high)
    }
    pub fn set(&mut self, v: ValueId, value: Value) {
        self.values[v.index()] = value;
    }
    pub fn addr(&mut self, a: AddressId) -> Value {
        let address = self.addr_parts(a);
        self.materialize(address)
    }
    pub fn addr_parts(&mut self, a: AddressId) -> Address {
        match self.addresses[a.index()] {
            AddressValue::Direct(value) => value,
            AddressValue::Snapshot(var) => self.b.use_var(var).into(),
        }
    }
    pub fn materialize(&mut self, address: Address) -> Value {
        if address.offset == 0 {
            address.base
        } else {
            self.b
                .ins()
                .iadd_imm_s(address.base, i64::from(address.offset))
        }
    }
    pub fn offset_address(&mut self, address: Address, offset: u64) -> Address {
        let offset = i64::from(address.offset).wrapping_add(offset as i64);
        if let Ok(offset) = i32::try_from(offset) {
            Address {
                base: address.base,
                offset,
            }
        } else {
            self.b.ins().iadd_imm_s(address.base, offset).into()
        }
    }
    fn edge(&self, e: EdgeId, args: &mut Vec<BlockArg>) -> ir::Block {
        let edge = &self.body.edges[e.index()];
        args.clear();
        args.extend(
            edge.args
                .get(&self.body.pools.values)
                .unwrap()
                .iter()
                .flat_map(|&v| self.parts(v).map(BlockArg::from)),
        );
        self.blocks[edge.target.index()]
    }
}
