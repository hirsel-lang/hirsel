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
                let place::SlotHome::ScalarVar(var, _) = self.slots[slot.index()] else {
                    unreachable!("promoted scalar slot");
                };
                let v = self.b.use_var(var);
                self.set(result, v);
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
                let place::SlotHome::ScalarVar(var, _) = self.slots[slot.index()] else {
                    unreachable!("promoted scalar slot");
                };
                let v = self.get(value);
                self.b.def_var(var, v);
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
            _ => {}
        }
        let a = self.addr_parts(address);
        if matches!(self.body.values[value.index()], Ty::Vector(_)) {
            self.store_vector(value, a);
            return Ok(());
        }
        let v = self.get(value);
        self.b
            .ins()
            .store(Self::program_mem_flags(), v, a.base, a.offset);
        Ok(())
    }

    pub(super) fn emit_call(&mut self, call: CallId) -> Result<()> {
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
        let dest = if signature.dest || signature.record.is_some() {
            let Arg::Address(dest) = actual[0] else {
                unreachable!("a destination or record is passed first by address")
            };
            Some(self.addr(dest))
        } else {
            None
        };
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
        for (&arg, record) in actual[usize::from(dest.is_some())..]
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
        let site = match call.callee {
            Callee::Direct(f) if !self.input.passes_caller_site(f) => {
                self.b.ins().iconst(types::I64, 0)
            }
            _ => self.site()?,
        };
        args.push(site);
        let inst = match call.callee {
            Callee::Direct(_) => {
                let f = self
                    .calls
                    .reference(self.object, &mut self.b, direct.unwrap());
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
        if !self.failures.call_is_infallible(call.callee) {
            self.call_failure(status, call.fail)?;
        }
        if signature.record.is_some() {
            abi::store_result(&mut self.b, signature, dest.unwrap(), &results);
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

fn pure_between_steps(body: &Body, inst: &Inst) -> bool {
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
        Inst::Simd { op, .. } => !op.can_fail() && !matches!(op, SimdOp::From | SimdOp::Lanes),
        Inst::Binary { op, left, .. } => !op.can_fail(body.values[left.index()]),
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
                _ if pure_between_steps(body, inst) => {}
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
        live.retain(|&v| counts[v] != 0);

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
}
