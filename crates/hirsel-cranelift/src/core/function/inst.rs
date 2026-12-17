use super::*;

impl Function<'_, '_, '_> {
    pub(super) fn bits(&mut self, t: Ty, bits: u64) -> Value {
        match ty(t) {
            types::F32 => self
                .b
                .ins()
                .f32const(ir::immediates::Ieee32::with_bits(bits as u32)),
            types::F64 => self
                .b
                .ins()
                .f64const(ir::immediates::Ieee64::with_bits(bits)),
            t => self.b.ins().iconst(t, bits as i64),
        }
    }

    pub(super) fn emit_address_inst(
        &mut self,
        address: AddressId,
        fail: Option<BlockId>,
    ) -> Result<()> {
        if matches!(
            self.promoted_addresses[address.index()],
            Some(
                crate::core::slots::PromotedAddress::ScalarSlot(_)
                    | crate::core::slots::PromotedAddress::CarrierSlot(_)
                    | crate::core::slots::PromotedAddress::CarrierWord(_, _)
                    | crate::core::slots::PromotedAddress::ResultDirect(_)
                    | crate::core::slots::PromotedAddress::ResultOkContainer(_)
                    | crate::core::slots::PromotedAddress::ResultOkField(_, _)
            )
        ) {
            return Ok(());
        }
        let v = self.address(address, fail)?;
        match self.addresses[address.index()] {
            AddressValue::Direct(_) => self.addresses[address.index()] = AddressValue::Direct(v),
            AddressValue::Snapshot(var) => {
                let v = self.materialize(v);
                self.b.def_var(var, v);
            }
        }
        Ok(())
    }

    pub(super) fn emit_read(
        &mut self,
        result: ValueId,
        address: AddressId,
        mode: c::ReadMode,
    ) -> Result<()> {
        match self.promoted_addresses[address.index()] {
            Some(crate::core::slots::PromotedAddress::ScalarSlot(slot)) => {
                let place::SlotHome::ScalarVar(low, high) = self.slots[slot.index()] else {
                    unreachable!("promoted scalar slot");
                };
                self.values[result.index()] = self.b.use_var(low);
                if let Some(high) = high {
                    self.high[result.index()] = self.b.use_var(high);
                }
                return Ok(());
            }
            Some(crate::core::slots::PromotedAddress::CarrierWord(slot, word)) => {
                let place::SlotHome::CarrierVars(vars) = self.slots[slot.index()] else {
                    unreachable!("promoted carrier slot");
                };
                let v = self.b.use_var(vars[word]);
                self.set(result, v);
                return Ok(());
            }
            Some(crate::core::slots::PromotedAddress::ResultOkField(home, field)) => {
                let var = self.result_home(home).fields[field].unwrap();
                let v = self.b.use_var(var);
                self.set(result, v);
                return Ok(());
            }
            _ => {}
        }
        let mut a = self.addr_parts(address);
        let result_ty = self.body.values[result.index()];
        if matches!(result_ty, Ty::Vector(_)) {
            self.load_vector(result, a);
            return Ok(());
        }
        if mode == c::ReadMode::PackEntry {
            let handle = self.materialize(a);
            a = self.b.ins().band_imm_s(handle, -2).into();
        } else if let Some(offset) = mode.locator_offset() {
            a.base = self.b.ins().iadd_imm_s(a.base, offset as i64);
        }
        let flags = Self::program_mem_flags();
        let mut v = self.b.ins().load(ty(result_ty), flags, a.base, a.offset);
        if matches!(mode, c::ReadMode::DescriptorCode | c::ReadMode::PackEntry) {
            let at = self.materialize(a);
            v = self.b.ins().iadd(at, v);
        }
        self.set(result, v);
        Ok(())
    }

    pub(super) fn emit_store(&mut self, address: AddressId, value: ValueId) -> Result<()> {
        match self.promoted_addresses[address.index()] {
            Some(crate::core::slots::PromotedAddress::ScalarSlot(slot)) => {
                let place::SlotHome::ScalarVar(low, high) = self.slots[slot.index()] else {
                    unreachable!("promoted scalar slot");
                };
                // Private SSA assignments cannot expose NaN payloads. Canonicalize
                // at bit observations, memory stores and returns as for any SSA value.
                self.b.def_var(low, self.get(value));
                if let Some(high) = high {
                    self.b.def_var(high, self.high[value.index()]);
                }
                return Ok(());
            }
            Some(crate::core::slots::PromotedAddress::CarrierWord(slot, word)) => {
                let place::SlotHome::CarrierVars(vars) = self.slots[slot.index()] else {
                    unreachable!("promoted carrier slot");
                };
                let v = self.get(value);
                self.b.def_var(vars[word], v);
                return Ok(());
            }
            Some(crate::core::slots::PromotedAddress::ResultOkField(home, field)) => {
                let var = self.result_home(home).fields[field].unwrap();
                let v = self.get(value);
                self.b.def_var(var, v);
                return Ok(());
            }
            _ => {}
        }
        let a = self.addr_parts(address);
        if matches!(self.body.values[value.index()], Ty::Vector(_)) {
            self.store_vector(value, a);
            return Ok(());
        }
        let mut v = self.get(value);
        if self.body.values[value.index()].is_float() {
            v = self.canonical(v);
        }
        self.b
            .ins()
            .store(Self::program_mem_flags(), v, a.base, a.offset);
        Ok(())
    }

    pub(in crate::core) fn emit_call(
        &mut self,
        call: CallId,
        deferred: Option<cranelift_module::FuncId>,
    ) -> Result<()> {
        let call = &self.body.calls[call.index()];
        if self
            .law
            .as_ref()
            .is_some_and(|law| law.delegates(self.input, call.callee))
        {
            self.law_hook(None, hirsel_core_layout::law::DELEGATE, None)?;
        }
        if let Callee::Runtime(op) = call.callee {
            return self.runtime_call(op, call);
        }
        if let Callee::PackExport(v) = call.callee {
            let signature = self.pack_signatures[call.signature.index()]
                .as_ref()
                .unwrap();
            let mut args = std::mem::take(&mut self.calls.args);
            args.clear();
            args.push(self.ctx());
            let actual = call.args.get(&self.body.pools.args).unwrap();
            let rest = if signature.dest {
                let Arg::Address(dest) = actual[0] else {
                    unreachable!("destination-passing calls take an address first")
                };
                args.push(self.addr(dest));
                &actual[1..]
            } else {
                args.push(self.b.ins().iconst(types::I64, 0));
                actual
            };
            for &arg in rest {
                match arg {
                    Arg::Value(v) => self.push_abi_parts(v, &mut args, false),
                    Arg::Address(a) => args.push(self.addr(a)),
                }
            }
            let target = self.get(v);
            let sig =
                self.calls
                    .pack_indirect(&mut self.b, call.signature.index(), &signature.clif);
            let inst = self.b.ins().call_indirect(sig, target, &args);
            self.calls.args = args;
            let status = self.b.inst_results(inst)[0];
            self.call_failure(status, call.fail)?;
            return Ok(());
        }
        let public = &self.signatures[call.signature.index()];
        let (signature, direct) = match call.callee {
            Callee::Direct(f) => match &self.private[f.index()] {
                Some((sig, id)) => (sig, Some(*id)),
                None => (public, Some(self.functions[f.index()])),
            },
            _ => (public, None),
        };
        let storage = signature
            .indirect
            .then(|| self.calls.storage(&mut self.b, signature.size));
        let mut args = std::mem::take(&mut self.calls.args);
        args.clear();
        if let Some(storage) = storage {
            args.push(storage);
        }
        if !matches!(call.callee, Callee::Direct(f) if self.private[f.index()].is_some()) {
            args.push(self.ctx());
        }
        let actual = call.args.get(&self.body.pools.args).unwrap();
        let mut promoted_dest = None;
        let dest = if signature.dest || signature.record.is_some() {
            let Arg::Address(dest_addr) = actual[0] else {
                unreachable!("a destination or record is passed first by address")
            };
            if let Some(crate::core::slots::PromotedAddress::ResultDirect(home)) =
                self.promoted_addresses[dest_addr.index()]
            {
                promoted_dest = Some(home);
                if signature.dest {
                    Some(self.result_cold_addr(home))
                } else {
                    None
                }
            } else {
                Some(self.addr(dest_addr))
            }
        } else {
            None
        };
        let has_dest_arg = signature.dest || signature.record.is_some();
        let mut closure_code = None;
        let mut closure_env = None;
        if let Callee::Closure(addr) = call.callee {
            let at = self.addr(addr);
            let flags = Self::program_mem_flags();
            closure_code = Some(self.b.ins().load(types::I64, flags, at, 0));
            closure_env = Some(self.b.ins().load(types::I64, flags, at, 8));
        }
        if signature.dest {
            args.push(dest.unwrap());
        }
        let param_records = if let Some(env) = closure_env {
            args.push(env);
            &signature.param_records[1..]
        } else {
            &signature.param_records[..]
        };
        for (&arg, record) in actual[usize::from(has_dest_arg)..]
            .iter()
            .zip(param_records)
        {
            match arg {
                Arg::Value(v) => self.push_abi_parts(v, &mut args, false),
                Arg::Address(a) => {
                    let address = self.addr(a);
                    if let Some(record) = *record {
                        abi::load_record(&mut self.b, record, address, &mut args);
                    } else {
                        args.push(address);
                    }
                }
            }
        }
        if signature.caller_site {
            let site = match call.callee {
                Callee::Direct(f) if !self.input.passes_caller_site(f) => {
                    self.b.ins().iconst(types::I64, 0)
                }
                _ => self.site()?,
            };
            args.push(site);
        }
        let inst = match call.callee {
            Callee::Direct(_) => {
                let f =
                    self.calls
                        .reference(self.object, &mut self.b, deferred.or(direct).unwrap());
                self.b.ins().call(f, &args)
            }
            Callee::Indirect(v) => {
                let v = self.get(v);
                let sig = self
                    .calls
                    .indirect(&mut self.b, call.signature.index(), &signature.clif);
                self.b.ins().call_indirect(sig, v, &args)
            }
            Callee::Closure(_) => {
                let code = closure_code.unwrap();
                let sig = self
                    .calls
                    .indirect(&mut self.b, call.signature.index(), &signature.clif);
                self.b.ins().call_indirect(sig, code, &args)
            }
            Callee::Runtime(_) | Callee::PackExport(_) => unreachable!("emitted above"),
        };
        self.calls.args = args;
        let mut returned = [Value::from_u32(0); 3];
        let len = self.b.inst_results(inst).len();
        returned[..len].copy_from_slice(self.b.inst_results(inst));
        let mut results = std::mem::take(&mut self.calls.results);
        results.clear();
        signature.unpack(&mut self.b, &returned[..len], storage, |value| {
            results.push(value)
        });
        let status = results.pop().unwrap();
        if signature.cold_result().is_some() {
            let is_ok = self.b.ins().icmp_imm_s(
                IntCC::Equal,
                status,
                i64::from(c::native_layout::OUTCOME_OK),
            );
            let ok_block = self.b.create_block();
            let not_ok = self.b.create_block();
            let done = self.b.create_block();
            self.b.set_cold_block(not_ok);
            self.b.ins().brif(is_ok, ok_block, &[], not_ok, &[]);
            self.b.switch_to_block(not_ok);
            if !self.failures.call_is_infallible(call.callee) {
                let raised = self.b.ins().icmp_imm_s(
                    IntCC::Equal,
                    status,
                    i64::from(c::native_layout::OUTCOME_RAISED),
                );
                let other_block = self.b.create_block();
                self.b.set_cold_block(other_block);
                self.checked_exit(raised, call.fail, other_block);
                self.b.switch_to_block(other_block);
            }
            if let Some(home) = promoted_dest {
                let r = self.result_home(home);
                let err_tag = self.b.ins().iconst(types::I32, i64::from(1 - r.ok.case));
                self.b.def_var(r.tag, err_tag);
            }
            self.b.ins().jump(done, &[]);
            self.b.switch_to_block(ok_block);
            if let Some(home) = promoted_dest {
                let r = self.result_home(home);
                let ok_tag = self.b.ins().iconst(types::I32, i64::from(r.ok.case));
                self.b.def_var(r.tag, ok_tag);
                for (k, &val) in results.iter().enumerate() {
                    self.b.def_var(r.fields[k].unwrap(), val);
                }
            } else {
                abi::store_result(&mut self.b, signature, dest.unwrap(), &results);
            }
            self.b.ins().jump(done, &[]);
            self.b.switch_to_block(done);
        } else {
            if !self.failures.call_is_infallible(call.callee) {
                self.call_failure(status, call.fail)?;
            }
            if let Some(home) = promoted_dest {
                let r = self.result_home(home);
                let ok_tag = self.b.ins().iconst(types::I32, i64::from(r.ok.case));
                self.b.def_var(r.tag, ok_tag);
                for (k, &val) in results.iter().enumerate() {
                    self.b.def_var(r.fields[k].unwrap(), val);
                }
            } else if signature.record.is_some() {
                abi::store_result(&mut self.b, signature, dest.unwrap(), &results);
            }
        }
        let mut physical = results.iter().copied();
        for &v in call.results.get(&self.body.pools.values).unwrap() {
            let t = self.body.values[v.index()];
            let native = crate::core::float_simd::ssa_type(t);
            for part in 0..=usize::from(simd::two_halves(t)) {
                let value = crate::core::float_simd::reinterpret(
                    &mut self.b,
                    native,
                    physical.next().unwrap(),
                );
                self.set_vector_part(v, part, value);
            }
        }
        self.calls.results = results;
        Ok(())
    }

    pub(super) fn emit_closure(&mut self, to: AddressId, code: ValueId, env: ValueId) {
        let to = self.addr(to);
        let code = self.get(code);
        let env = self.get(env);
        let flags = Self::program_mem_flags();
        self.b.ins().store(flags, code, to, 0);
        self.b.ins().store(flags, env, to, 8);
    }
}

fn pure_between_steps(
    body: &Body,
    safe_arith: &[bool],
    promoted_addresses: &[Option<crate::core::slots::PromotedAddress>],
    slots: &[place::SlotHome],
    index: usize,
    inst: &Inst,
) -> bool {
    match *inst {
        Inst::BuiltinUse { .. }
        | Inst::Const { .. }
        | Inst::Compare { .. }
        | Inst::IntArith { .. }
        | Inst::Convert { .. }
        | Inst::SimdExtract { .. }
        | Inst::SimdShuffle { .. }
        | Inst::SimdTernary {
            op: SimdTernaryOp::Select,
            ..
        } => true,
        Inst::Read { address, .. } | Inst::Store { address, .. } => matches!(
            promoted_addresses[address.index()],
            Some(crate::core::slots::PromotedAddress::ScalarSlot(_))
        ),
        Inst::StorageDead { .. } => true,
        Inst::StorageLive { slot } => matches!(
            slots[slot.index()],
            place::SlotHome::ScalarVar(_, _) | place::SlotHome::ResultVars(_)
        ),
        Inst::Address {
            address,
            fail: None,
        } => matches!(
            promoted_addresses[address.index()],
            Some(
                crate::core::slots::PromotedAddress::ScalarSlot(_)
                    | crate::core::slots::PromotedAddress::CarrierSlot(_)
                    | crate::core::slots::PromotedAddress::CarrierWord(_, _)
                    | crate::core::slots::PromotedAddress::ResultDirect(_)
                    | crate::core::slots::PromotedAddress::ResultOkContainer(_)
                    | crate::core::slots::PromotedAddress::ResultOkField(_, _)
            )
        ),
        Inst::Simd { op, .. } => !op.can_fail() && !matches!(op, SimdOp::From | SimdOp::Lanes),
        Inst::Binary { op, left, .. } => {
            !op.can_fail(body.values[left.index()]) || safe_arith[index]
        }
        Inst::Unary { op, operand, .. } => {
            op != UnaryOp::Neg || body.values[operand.index()].is_float()
        }
        Inst::ScalarUnary { op, .. } => op != ScalarUnaryOp::Round,
        _ => false,
    }
}

fn operand_uses(body: &Body) -> Vec<usize> {
    let mut counts = vec![0; body.values.len() + body.addresses.len()];
    for inst in &body.insts {
        for i in c::extent::operands(body, inst).0 {
            counts[i] += 1;
        }
    }
    for i in 0..body.blocks.len() {
        for v in c::extent::terminator_uses(body, i) {
            counts[v] += 1;
        }
    }
    counts
}

impl Function<'_, '_, '_> {
    pub(super) fn step_run(
        &mut self,
        start: usize,
        rest: &[Inst],
        fail: Option<BlockId>,
        remaining: &mut Option<Vec<usize>>,
    ) -> Result<usize> {
        let body = self.body;
        let mut last = 0;
        let mut count = 1i64;
        for (i, inst) in rest.iter().enumerate().skip(1) {
            match inst {
                Inst::Step { fail: next } if *next == fail => {
                    count += 1;
                    last = i;
                }
                _ if pure_between_steps(
                    body,
                    &self.safe_arith,
                    &self.promoted_addresses,
                    &self.slots,
                    start + i,
                    inst,
                ) => {}
                _ => break,
            }
        }
        if last == 0 {
            self.instruction(&rest[0])?;
            return Ok(1);
        }

        // All exits share the first Step's cleanup, so none can use a value
        // defined inside the run. Only pass escaping definitions to the join.
        let run = &rest[..=last];
        let counts = remaining.get_or_insert_with(|| operand_uses(body));
        let mut live = Vec::new();
        for inst in run {
            let (inputs, outputs) = c::extent::operands(body, inst);
            for input in inputs {
                counts[input] -= 1;
            }
            live.extend(outputs);
        }
        // Promoted addresses have no runtime representation at the join.
        live.retain(|&v| v < body.values.len() && counts[v] != 0);

        let flags = self.step_mem_flags();
        let ctx = self.ctx();
        let field = memory_layout::CONTEXT_STEPS as i32;
        let before = self.b.ins().load(types::I64, flags, ctx, field);
        let fits = self
            .b
            .ins()
            .icmp_imm_s(IntCC::SignedGreaterThan, before, count);
        let fast = self.b.create_block();
        let checked = self.b.create_block();
        let join = self.b.create_block();
        self.b.set_cold_block(checked);
        self.b.ins().brif(fits, fast, &[], checked, &[]);
        let mut args = Vec::new();
        for path in [fast, checked] {
            self.b.switch_to_block(path);
            if path == fast {
                let after = self.b.ins().iadd_imm_s(before, -count);
                self.b.ins().store(flags, after, ctx, field);
            }
            for (offset, inst) in run.iter().enumerate() {
                let step = matches!(inst, Inst::Step { .. });
                if path == fast && step {
                    continue;
                }
                let index = start + offset;
                self.at_anchor(
                    body.inst_anchors.get(index).copied().flatten(),
                    index as u32 + 1,
                );
                self.contain.row = index;
                self.instruction(inst)?;
                if step {
                    let ready = self.b.current_block().unwrap();
                    self.b.set_cold_block(ready);
                }
            }
            args.clear();
            for &v in &live {
                for value in self.parts(ValueId(v as u32)) {
                    args.push(BlockArg::Value(value));
                }
            }
            self.b.ins().jump(join, &args);
        }
        for v in live {
            let ty = self.b.func.dfg.value_type(self.values[v]);
            self.values[v] = self.b.append_block_param(join, ty);
            if simd::two_halves(body.values[v]) {
                self.high[v] = self.b.append_block_param(join, ty);
            }
        }
        self.b.switch_to_block(join);
        Ok(run.len())
    }

    pub(super) fn instruction(&mut self, inst: &Inst) -> Result<()> {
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
                if let Some(super::super::slots::PromotedAddress::ResultDirect(home)) =
                    self.promoted_addresses[address.index()]
                {
                    if !matches!(self.result_home(home).cold, place::ResultCold::None) {
                        let cold = self.result_cold_addr(home);
                        self.set(result, cold);
                    }
                } else {
                    let pointer = self.addr(address);
                    self.set(result, pointer);
                }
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
                    let safe = c::failure::constant_safe(op, t, self.constants[right.index()])
                        || self.safe_arith[self.contain.row];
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
            Inst::Call { call } => self.emit_call(call, None)?,
            Inst::Closure { to, code, env } => self.emit_closure(to, code, env),
            Inst::Carrier { to, kind } => self.write_carrier(to, kind),
            _ => self.memory(inst)?,
        }
        Ok(())
    }
}
