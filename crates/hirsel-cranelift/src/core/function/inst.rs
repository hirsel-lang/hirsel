use super::*;

impl Function<'_, '_, '_> {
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
