use super::*;
use c::paired_work::{Operand, Pair};

impl Function<'_, '_, '_> {
    pub(in crate::core) fn emit_pair(
        &mut self,
        pair: &Pair,
        site: Value,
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
        if pair.symbol != hirsel_core_work_progress {
            params.push(U);
            args.push(site);
        }
        let status = self.ctx_call(pair.symbol, &params, &[K], &args)?[0];
        self.call_failure(status, fail)?;
        if let Some((v, slot)) = output {
            let t = ty(self.body.values[v.index()]);
            let value = self.b.ins().load(t, MemFlagsData::trusted(), slot, 0);
            self.set(v, value);
        }
        Ok(())
    }
}

impl Function<'_, '_, '_> {
    pub(in crate::core) fn begin_repeat(&mut self, call: &CallSite, cursor: Value) -> Result<()> {
        let mut args = vec![cursor];
        for &arg in call.args.get(&self.body.pools.args).unwrap() {
            let Arg::Value(v) = arg else {
                unreachable!("work arguments are words")
            };
            args.push(self.get(v));
        }
        args.push(self.site()?);
        let status = self.ctx_call(hirsel_core_work_begin, &[P, P, U, U, U, U], &[K], &args)?[0];
        self.call_failure(status, call.fail)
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
        let finish = self.b.ins().iconst(types::I64, 0);
        let status = self.ctx_call(hirsel_core_work_next, &[P, P, U], &[K], &[cursor, finish])?[0];
        self.checked_exit(status, r.fail, resume);
        self.b.switch_to_block(resume);
        Ok(())
    }
}
