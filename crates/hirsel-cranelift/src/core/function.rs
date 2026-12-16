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
    pub constants: &'c [Option<u64>],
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
    pub calls: calls::Calls<'c>,
    pub testing: bool,
    pub empty_bounds: &'c c::byte_scopes::NativeRows,
    pub scope_omitted: Option<cranelift_frontend::Variable>,
    pub contain: super::contain::State,
    pub observe_charge: bool,
    pub(super) law: Option<c::law::Hooks>,
    pub(super) coverage: Option<super::coverage::Flags>,
}

pub(super) fn emit(
    object: &mut ObjectModule,
    mut b: FunctionBuilder<'_>,
    id: FuncId,
    signature: &abi::Signature,
    tables: &super::Tables<'_>,
    coverage: Option<&super::coverage::Record>,
    empty_bounds: &c::byte_scopes::NativeRows,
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
    let slot_plan = super::slots::analyze(input, layouts, body, &returns, &fills);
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
    let caller_site = if signature.pack_export {
        b.ins().iconst(types::I64, 0)
    } else {
        *params.last().unwrap()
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
    let mut slots = Vec::with_capacity(body.slots.len());
    for (i, &s) in body.slots.iter().enumerate() {
        if returns.slots.get(i) == Some(&true) {
            let dest = body.blocks[0].params.get(&body.pools.values).unwrap()[0];
            slots.push(place::SlotHome::Address(values[dest.index()]));
            continue;
        }
        if returns.home(i) != i {
            slots.push(place::SlotHome::Address(zero_addr));
            continue;
        }
        if slot_plan.scalar[i] {
            let PlaceTy::Value(t) = s else {
                unreachable!("scalar promoted slot");
            };
            let clif_ty = ty(t);
            let var = b.declare_var(clif_ty);
            let zero = match clif_ty {
                types::F32 => b.ins().f32const(0.0),
                types::F64 => b.ins().f64const(0.0),
                _ => b.ins().iconst(clif_ty, 0),
            };
            b.def_var(var, zero);
            slots.push(place::SlotHome::ScalarVar(var, clif_ty));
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
            let place::SlotHome::Stack(slot) = slots[home] else {
                unreachable!("a shared aggregate has a stack allocation")
            };
            slots[i] = place::SlotHome::Stack(slot);
        }
    }
    let coverage = coverage.map(|record| super::coverage::Flags::new(record, object, b.func));
    let scope_omitted = (!empty_bounds.is_empty()).then(|| b.declare_var(types::I8));
    let mut f = Function {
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
        constants,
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
                if repeats.starts.contains(&index)
                    && let Inst::Call { call } = *inst
                {
                    self.begin_repeat(&body.calls[call.index()], cursor.unwrap())?;
                } else if let Some(pair) = pairs.get(&index) {
                    let site = self.site()?;
                    self.emit_pair(pair, site, inst.fail(body), cursor)?;
                } else if offset == 0
                    || !pairs
                        .get(&(index - 1))
                        .is_some_and(paired_work::Pair::consumes_next)
                {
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
            if let Some(&repeat) = repeats.latches.get(&i) {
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
                    for &v in range.get(&body.pools.values).unwrap() {
                        self.push_abi_parts(v, &mut results, true);
                    }
                    if let Some(record) = self.signature.record {
                        if body.parked_returns.contains(&BlockId(i as u32)) {
                            results.extend(record.fields().iter().map(|&(_, t)| self.bits(t, 0)));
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
                    self.b.ins().brif(cond, yes, &ya, no, &na);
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
    fn instruction(&mut self, inst: &Inst) -> Result<()> {
        match *inst {
            Inst::Simd { .. }
            | Inst::SimdTernary { .. }
            | Inst::SimdShuffle { .. }
            | Inst::SimdExtract { .. } => self.simd_instruction(inst)?,
            Inst::PutLanes { to, vector, count } => self.put_lanes(to, vector, count),
            Inst::Const { result, bits } => {
                let v = self.bits(self.body.values[result.index()], bits);
                self.set(result, v);
            }
            Inst::LayoutConst { .. } => unreachable!("engine-private operands are resolved"),
            Inst::Pointer { result, address } => {
                let pointer = self.addr(address);
                self.set(result, pointer);
            }
            Inst::ReadStatic { result, data } => {
                let global = self
                    .object
                    .declare_data_in_func(self.statics[data.index()], self.b.func);
                let v = self.b.ins().symbol_value(types::I64, global);
                self.set(result, v);
            }
            Inst::FunctionRef { result, function } => {
                let func = self.calls.reference(
                    self.object,
                    &mut self.b,
                    self.functions[function.index()],
                );
                let v = self.b.ins().func_addr(types::I64, func);
                self.set(result, v);
            }
            Inst::DescriptorRef {
                result, function, ..
            } => {
                let data = self.descriptors[function.index()]
                    .expect("every described function of the unit has a descriptor");
                let global = self.object.declare_data_in_func(data, self.b.func);
                let v = self.b.ins().symbol_value(types::I64, global);
                self.set(result, v);
            }
            Inst::CompactWidth { result, word, .. } => {
                let v = self.get(word);
                self.set(result, v);
            }
            Inst::Unary {
                result,
                op,
                operand,
                fail,
            } => {
                let v = self.get(operand);
                let t = self.body.values[operand.index()];
                let v = match op {
                    UnaryOp::Neg if t.is_float() => self.b.ins().fneg(v),
                    UnaryOp::Neg => {
                        let zero = self.b.ins().iconst(ty(t), 0);
                        let (value, overflow) = self.b.ins().ssub_overflow(zero, v);
                        self.guard(overflow, 0, fail)?;
                        value
                    }
                    UnaryOp::Not => self.b.ins().icmp_imm_s(ir::condcodes::IntCC::Equal, v, 0),
                    UnaryOp::BitNot => self.b.ins().bnot(v),
                };
                self.set(result, v);
            }
            Inst::Binary {
                result,
                op,
                left,
                right,
                fail,
            } => {
                let t = self.body.values[left.index()];
                let l = self.get(left);
                let r = self.get(right);
                let v = if op.can_fail(t) {
                    let safe = c::failure::constant_safe(op, t, self.constants[right.index()]);
                    self.checked_binary(op, t, l, r, safe, fail)?
                } else {
                    self.binary(op, t, l, r)?
                };
                self.set(result, v);
            }
            Inst::Compare {
                result,
                op,
                left,
                right,
            } => {
                let t = self.body.values[left.index()];
                let l = self.get(left);
                let r = self.get(right);
                let v = self.compare(op, t, l, r);
                self.set(result, v);
            }
            Inst::Convert {
                result,
                flag,
                operand,
                mode,
            } => {
                let from = self.body.values[operand.index()];
                let to = self.body.values[result.index()];
                let v = self.get(operand);
                let (v, f) = self.convert(mode, from, to, v);
                self.set(result, v);
                if let Some(flag) = flag {
                    self.set(flag, f.unwrap());
                }
            }
            Inst::IntArith {
                result,
                flag,
                op,
                mode,
                left,
                right,
            } => {
                let t = self.body.values[left.index()];
                let l = self.get(left);
                let r = self.get(right);
                let (v, f) = self.arith(op, mode, t, l, r);
                self.set(result, v);
                if let Some(flag) = flag {
                    self.set(flag, f);
                }
            }
            Inst::MulAdd {
                result,
                left,
                right,
                addend,
            } => {
                let l = self.get(left);
                let r = self.get(right);
                let a = self.get(addend);
                let v = self.b.ins().fma(l, r, a);
                self.set(result, v);
            }
            Inst::ScalarUnary {
                result,
                op,
                operand,
            } => {
                let v = self.get(operand);
                let v = self.scalar_unary(op, v)?;
                self.set(result, v);
            }
            Inst::StorageLive { slot } => self.zero_slot(slot)?,
            Inst::StorageDead { .. }
            | Inst::BuiltinUse { .. }
            | Inst::LoopIteration
            | Inst::Prefetch { .. } => {}
            Inst::Address { address, fail } => self.emit_address_inst(address, fail)?,
            Inst::Read {
                result,
                address,
                mode,
            } => self.emit_read(result, address, mode)?,
            Inst::Store { address, value } => self.emit_store(address, value)?,
            Inst::UpdateMask {
                result,
                mask,
                field,
                initialized,
            } => {
                let v = self.get(mask);
                let bit = 1u64 << field;
                let v = if initialized {
                    self.b.ins().bor_imm_s(v, bit as i64)
                } else {
                    self.b.ins().band_imm_s(v, !bit as i64)
                };
                self.set(result, v);
            }
            Inst::Call { call } => self.emit_call(call)?,
            Inst::Closure { to, code, env } => self.emit_closure(to, code, env),
            Inst::Carrier { to, kind } => self.write_carrier(to, kind),
            _ => self.memory(inst)?,
        }
        Ok(())
    }
}
