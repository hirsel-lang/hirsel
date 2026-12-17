use super::*;
use c::paired_work::{Operand, Pair};

impl Function<'_, '_, '_> {
    pub(in crate::core) fn emit_pair(
        &mut self,
        pair: &Pair,
        fail: Option<BlockId>,
        cursor: Option<Value>,
    ) -> Result<()> {
        if let [
            Operand::Address(row),
            Operand::Word(base),
            Operand::Span(span),
        ] = pair.args[..]
        {
            return self.transfer_spans(row, base, span, Some(span.fail));
        }
        let mut params = vec![P];
        let mut args = Vec::new();
        let mut output = None;
        for &operand in &pair.args {
            params.push(
                if matches!(operand, Operand::Word(_) | Operand::Immediate(_)) {
                    U
                } else {
                    P
                },
            );
            args.push(match operand {
                Operand::Span(_) => unreachable!("a transfer is a complete pair"),
                Operand::Immediate(n) => self.b.ins().iconst(types::I64, n as i64),
                Operand::Pointer(v) | Operand::Word(v) => self.get(v),
                Operand::Address(a) => self.addr(a),
                Operand::Output(v) | Operand::InOut(_, v) => {
                    let slot = cursor.unwrap();
                    if let Operand::InOut(seed, _) = operand {
                        let seed = self.get(seed);
                        self.b.ins().store(MemFlagsData::trusted(), seed, slot, 0);
                    }
                    output = Some((v, slot));
                    slot
                }
            });
        }
        let fast = self.paid_pair(pair, &args)?;
        if pair.symbol != hirsel_core_work_progress {
            params.push(U);
            args.push(self.site()?);
        }
        let status = self.ctx_call(pair.symbol, &params, &[K], &args)?[0];
        self.call_failure(status, fail)?;
        if let Some((v, slot)) = output {
            let t = ty(self.body.values[v.index()]);
            let value = self.b.ins().load(t, MemFlagsData::trusted(), slot, 0);
            let value = if let Some(join) = fast {
                self.b.ins().jump(join, &[value.into()]);
                self.b.switch_to_block(join);
                self.b.block_params(join)[0]
            } else {
                value
            };
            self.set(v, value);
        } else if let Some(join) = fast {
            self.b.ins().jump(join, &[]);
            self.b.switch_to_block(join);
        }
        Ok(())
    }

    fn paid_pair(&mut self, pair: &Pair, args: &[Value]) -> Result<Option<ir::Block>> {
        if self.observe_charge || self.testing {
            return Ok(None);
        }
        let units = match pair.symbol {
            hirsel_core_copy_work => args[2],
            hirsel_core_compare_work => self.b.ins().iadd(args[1], args[3]),
            _ => return Ok(None),
        };
        let count = self.bulk_steps(units, hirsel_core_ids::work_steps::table::COPY);
        let mut room = count;
        self.step_room(count, &mut room);
        let paid = self.b.create_block();
        let checked = self.b.create_block();
        let join = self.b.create_block();
        self.b.set_cold_block(checked);
        self.b.ins().brif(room, paid, &[], checked, &[]);
        self.b.switch_to_block(paid);
        self.step_paid(count);
        if pair.symbol == hirsel_core_copy_work {
            // A zero length may accompany a null pointer. Avoid libc then.
            let copy = self.b.create_block();
            self.b.ins().brif(units, copy, &[], join, &[]);
            self.b.switch_to_block(copy);
            self.c_call(native_import::memmove, &[P, P, U], &[P], &args[..3])?;
            self.b.ins().jump(join, &[]);
        } else {
            let order = self.c_call(
                hirsel_core_compare_bytes,
                &[P, U, P, U],
                &[Ty::Scalar(Scalar::I8)],
                &args[..4],
            )?[0];
            self.b.append_block_param(join, types::I8);
            self.b.ins().jump(join, &[order.into()]);
        }
        self.b.switch_to_block(checked);
        Ok(Some(join))
    }
}

impl Function<'_, '_, '_> {
    fn bulk_steps(&mut self, units: Value, work: hirsel_core_ids::work_steps::Work) -> Value {
        // ceil(units / quantum) without overflowing the sum of two spans.
        debug_assert_eq!(work.weight, 0);
        let bulk = self.b.ins().ushr_imm(units, i64::from(work.shift));
        let rem = self.b.ins().band_imm(units, (work.quantum() - 1) as i64);
        let extra = self
            .b
            .ins()
            .icmp_imm(ir::condcodes::IntCC::NotEqual, rem, 0);
        let extra = self.b.ins().uextend(types::I64, extra);
        self.b.ins().iadd(bulk, extra)
    }

    pub(in crate::core) fn begin_repeat(
        &mut self,
        call: &CallSite,
        cursor: Value,
        inline: Option<paired_work::Repeat>,
    ) -> Result<Option<(Value, Option<cranelift_frontend::Variable>)>> {
        let fast = inline.map(|r| {
            let count = if let Some(cost) = r.single {
                self.b.ins().iconst(types::I64, cost as i64)
            } else {
                let units = self.get(r.units);
                self.bulk_steps(units, r.work)
            };
            let mut room = count;
            self.step_room(count, &mut room);
            let paid = self.b.create_block();
            let checked = self.b.create_block();
            let ready = self.b.create_block();
            self.b.set_cold_block(checked);
            self.b.ins().brif(room, paid, &[], checked, &[]);
            self.b.switch_to_block(paid);
            self.step_paid(count);
            let limit = r.single.is_none().then(|| {
                let end = self.b.declare_var(types::I64);
                let bound = self.repeat_operand(r.bound);
                self.b.def_var(end, bound);
                end
            });
            self.b.ins().jump(ready, &[]);
            self.b.switch_to_block(checked);
            (room, ready, limit, r)
        });
        let mut args = vec![cursor];
        for &arg in call.args.get(&self.body.pools.args).unwrap() {
            let Arg::Value(v) = arg else {
                unreachable!("work arguments are words")
            };
            args.push(self.get(v));
        }
        args.push(self.site()?);
        let status = self.ctx_call(hirsel_core_work_begin, &[P, P, U, U, U, U], &[K], &args)?[0];
        self.call_failure(status, call.fail)?;
        if let Some((room, ready, limit, r)) = fast {
            if let Some(end) = limit {
                self.offered_end(r, cursor, end);
            }
            self.b.ins().jump(ready, &[]);
            self.b.switch_to_block(ready);
            Ok(Some((room, limit)))
        } else {
            Ok(None)
        }
    }

    // A literal used by the loop can follow work_steps in the preheader.
    fn repeat_operand(&mut self, id: ValueId) -> Value {
        if let Some(word) = self.constants[id.index()] {
            self.b.ins().iconst(types::I64, word as i64)
        } else {
            self.get(id)
        }
    }

    fn offered_end(
        &mut self,
        r: paired_work::Repeat,
        cursor: Value,
        limit: cranelift_frontend::Variable,
    ) {
        let end = self
            .b
            .ins()
            .load(types::I64, MemFlagsData::trusted(), cursor, 0);
        let width = self.b.ins().iconst(types::I64, r.width as i64);
        let count = self.b.ins().udiv(end, width);
        let initial = self.repeat_operand(r.initial);
        let bound = self.b.ins().iadd(initial, count);
        self.b.def_var(limit, bound);
    }

    // One induction test per iteration. A checked span can end inside
    // a column item, so use only its complete items before settlement.
    pub(in crate::core) fn finish_repeat(
        &mut self,
        r: paired_work::Repeat,
        cursor: Value,
        (paid, limit): (Value, Option<cranelift_frontend::Variable>),
        more: Value,
        body: ir::Block,
    ) -> Result<()> {
        let done = self.b.create_block();
        let settle = self.b.create_block();
        let resume = self.b.create_block();
        self.b.set_cold_block(settle);
        let offered = if let Some(end) = limit {
            let index = self.get(r.index);
            let bound = self.b.use_var(end);
            self.b
                .ins()
                .icmp(ir::condcodes::IntCC::UnsignedLessThan, index, bound)
        } else {
            more
        };
        self.b.ins().brif(offered, body, &[], done, &[]);
        self.b.switch_to_block(done);
        let finished = if limit.is_some() {
            let index = self.get(r.index);
            let initial = self.get(r.initial);
            let empty = self
                .b
                .ins()
                .icmp(ir::condcodes::IntCC::Equal, index, initial);
            self.b.ins().bor(paid, empty)
        } else {
            paid
        };
        self.b.ins().brif(finished, resume, &[], settle, &[]);
        self.b.switch_to_block(settle);
        if let Some(end) = limit {
            let checked = self.b.create_block();
            self.settle_repeat(r, cursor, checked)?;
            self.offered_end(r, cursor, end);
            self.b.ins().brif(more, body, &[], resume, &[]);
            self.b.switch_to_block(resume);
            Ok(())
        } else {
            self.settle_repeat(r, cursor, resume)
        }
    }

    pub(in crate::core) fn advance_repeat(
        &mut self,
        r: paired_work::Repeat,
        cursor: Value,
    ) -> Result<()> {
        let next = self.get(r.next);
        let initial = self.get(r.initial);
        let written = self.b.ins().isub(next, initial);
        let bytes = self.b.ins().imul_imm(written, r.width as i64);
        let end = self
            .b
            .ins()
            .load(types::I64, MemFlagsData::trusted(), cursor, 0);
        let more = if r.split_item() {
            let room = self.b.ins().isub(end, bytes);
            self.b.ins().icmp_imm_u(
                ir::condcodes::IntCC::UnsignedGreaterThanOrEqual,
                room,
                r.width as i64,
            )
        } else {
            self.b
                .ins()
                .icmp(ir::condcodes::IntCC::NotEqual, bytes, end)
        };
        let settle = self.b.create_block();
        let resume = self.b.create_block();
        self.b.ins().brif(more, resume, &[], settle, &[]);
        self.b.switch_to_block(settle);
        self.settle_repeat(r, cursor, resume)
    }

    fn settle_repeat(
        &mut self,
        r: paired_work::Repeat,
        cursor: Value,
        resume: ir::Block,
    ) -> Result<()> {
        let finish = self.b.ins().iconst(types::I64, 0);
        let status = self.ctx_call(hirsel_core_work_next, &[P, P, U], &[K], &[cursor, finish])?[0];
        self.checked_exit(status, r.fail, resume);
        self.b.switch_to_block(resume);
        Ok(())
    }
}
