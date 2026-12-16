use super::*;
use hirsel_core_ir::paired_work::{Operand, Pair};

impl FunctionEmitter<'_> {
    pub(super) fn paired_instruction(
        &mut self,
        index: usize,
        offset: usize,
        inst: &Inst,
        pairs: &paired_work::Pairs,
        repeats: &paired_work::Repeats,
        cursor: Option<&Value>,
    ) -> bool {
        let body = self.body;
        if repeats.starts.contains(&index)
            && let Inst::Call { call } = *inst
        {
            self.anchor = body.inst_anchors[index];
            self.row = index;
            self.begin_repeat(&body.calls[call.index()], cursor.unwrap());
            self.ends_after(index);
            return true;
        }
        if let Some(pair) = pairs.get(&index) {
            self.anchor = body.inst_anchors[index];
            self.row = index;
            self.emit_pair(pair, inst.fail(body), cursor);
            self.ends_after(index);
            if pair.consumes_next() {
                self.ends_after(index + 1);
            }
            return true;
        }
        offset > 0 && pairs.get(&(index - 1)).is_some_and(Pair::consumes_next)
    }

    pub(super) fn zero_work(
        &mut self,
        block: ValueId,
        at: ValueId,
        args: &[Value],
        fail: Option<BlockId>,
    ) {
        let base = self.numeric(block);
        let dest = self.numeric(at);
        let site = self.site_word();
        let status = self.runtime_bool(
            hirsel_core_zero_work,
            &[
                ptr(CONTEXT),
                ptr(base),
                ptr(dest),
                word(args[0].clone()),
                word(args[1].clone()),
                word(args[2].clone()),
                word(site),
            ],
            &CallAttrs::default(),
        );
        let failed = self.cmp(Predicate::Ne, &Type::I8, &status, &int(0));
        self.branch_failure(&failed, fail, None);
    }

    fn emit_pair(&mut self, pair: &Pair, fail: Option<BlockId>, cursor: Option<&Value>) {
        if let [
            Operand::Address(row),
            Operand::Word(base),
            Operand::Span(span),
        ] = pair.args[..]
        {
            return self.transfer_spans(row, base, span, Some(span.fail));
        }
        let mut args = vec![ptr(CONTEXT)];
        let mut output = None;
        for &operand in &pair.args {
            args.push(match operand {
                Operand::Pointer(v) => ptr(self.numeric(v)),
                Operand::Address(a) => ptr(self.address(a)),
                Operand::Span(_) => unreachable!("a transfer is a complete pair"),
                Operand::Immediate(n) => word(int(n)),
                Operand::Word(v) => word(self.numeric(v)),
                Operand::Output(v) | Operand::InOut(_, v) => {
                    let t = ty(self.vty(v));
                    let slot = cursor.unwrap().clone();
                    if let Operand::InOut(seed, _) = operand {
                        let seed = self.numeric(seed);
                        self.store(&t, &seed, &slot, 8);
                    }
                    output = Some((v, t, slot.clone()));
                    ptr(slot)
                }
            });
        }
        if pair.symbol != hirsel_core_work_progress {
            args.push(word(self.site_word()));
        }
        let status = self.runtime_bool(pair.symbol, &args, &CallAttrs::default());
        let failed = self.cmp(Predicate::Ne, &Type::I8, &status, &int(0));
        self.branch_failure(&failed, fail, None);
        if let Some((v, t, slot)) = output {
            let value = self.load(&t, &slot, 8);
            self.put(v, &value);
        }
    }
}

impl FunctionEmitter<'_> {
    fn begin_repeat(&mut self, call: &CallSite, cursor: &Value) {
        let mut args = vec![ptr(CONTEXT), ptr(cursor.clone())];
        for &arg in call.args.get(&self.body.pools.args).unwrap() {
            let Arg::Value(v) = arg else {
                unreachable!("work arguments are words")
            };
            args.push(word(self.numeric(v)));
        }
        args.push(word(self.site_word()));
        let status = self.runtime_bool(hirsel_core_work_begin, &args, &CallAttrs::default());
        let failed = self.cmp(Predicate::Ne, &Type::I8, &status, &int(0));
        self.branch_failure(&failed, call.fail, None);
    }

    pub(super) fn advance_repeat(&mut self, r: paired_work::Repeat, cursor: &Value) {
        let next = self.numeric(r.next);
        let initial = self.numeric(r.initial);
        let written = self.bin(Binary::Sub, &Type::I64, &next, &initial);
        let bytes = self.bin(Binary::Mul, &Type::I64, &written, &int(r.width));
        let end = self.load(&Type::I64, cursor, 8);
        let more = if r.split_item() {
            let room = self.bin(Binary::Sub, &Type::I64, &end, &bytes);
            self.cmp(Predicate::Uge, &Type::I64, &room, &int(r.width))
        } else {
            self.cmp(Predicate::Ne, &Type::I64, &bytes, &end)
        };
        let n = self.counter();
        let settle = Label::new("work_advance", n);
        let resume = Label::new("work_resume", n);
        self.likely(&more, resume, settle);
        self.block(settle);
        let status = self.runtime_bool(
            hirsel_core_work_next,
            &[ptr(CONTEXT), ptr(cursor.clone()), word(int(0))],
            &CallAttrs::default(),
        );
        let failed = self.cmp(Predicate::Ne, &Type::I8, &status, &int(0));
        self.branch_failure(&failed, r.fail, None);
        self.br(resume);
        self.block(resume);
    }
}
