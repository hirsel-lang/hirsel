use super::*;
use hirsel_core_ir::paired_work::{Operand, Pair};

// Only one verified leaf can be live. This private scalar promotes to the
// induction limit phi, independent of the address-taken runtime cursor.
const REPEAT_END: Local = Local::Named("repeat_end");

impl FunctionEmitter<'_> {
    pub(super) fn repeat_storage(
        &mut self,
        words: u64,
        repeats: &paired_work::Repeats,
    ) -> Option<Value> {
        if self.inline_repeats() && repeats.starts.values().any(|r| r.single.is_none()) {
            self.sink.alloca(REPEAT_END, &Type::I64, 8);
        }
        (words != 0).then(|| self.temp(Type::words(words)))
    }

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
        if let Some(repeat) = repeats.starts.get(&index)
            && let Inst::Call { call } = *inst
        {
            self.anchor = body.inst_anchors[index];
            self.row = index;
            self.begin_repeat(&body.calls[call.index()], cursor.unwrap(), *repeat);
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
        let fast = self.paid_pair(pair, &args[1..]);
        if pair.symbol != hirsel_core_work_progress {
            args.push(word(self.site_word()));
        }
        let status = self.runtime_bool(pair.symbol, &args, &CallAttrs::default());
        let failed = self.cmp(Predicate::Ne, &Type::I8, &status, &int(0));
        self.branch_failure(&failed, fail, None);
        if let Some((v, t, slot)) = output {
            let value = self.load(&t, &slot, 8);
            let value = if let Some((join, Some(result))) = fast {
                let checked = self.current.unwrap();
                self.br(join);
                self.block(join);
                self.emit(Operation::Phi(&t, &[result, (value, checked)]))
            } else {
                value
            };
            self.put(v, &value);
        } else if let Some((join, None)) = fast {
            self.br(join);
            self.block(join);
        }
    }

    /// The pair proof fixes the COPY row, including both lengths for an
    /// order comparison. Only the miss can suspend or publish through a slot.
    fn paid_pair(&mut self, pair: &Pair, args: &[CArg]) -> Option<(Label, Option<(Value, Label)>)> {
        if self.observe_charge || self.test_hooks {
            return None;
        }
        let units = match pair.symbol {
            hirsel_core_copy_work => args[2].1.clone(),
            hirsel_core_compare_work => self.bin(Binary::Add, &Type::I64, &args[1].1, &args[3].1),
            _ => return None,
        };
        let work = hirsel_core_ids::work_steps::table::COPY;
        let count = self.work_count(&units, &int(work.shift), &int(work.weight));
        let room = self.step_room(&count);
        let id = self.counter();
        let paid = Label::new("pair_paid", id);
        let checked = Label::new("pair_checked", id);
        let join = Label::new("pair_ready", id);
        self.likely(&room, paid, checked);
        self.block(paid);
        self.step_paid(&count);
        let result = if pair.symbol == hirsel_core_copy_work {
            // The intrinsic permits null pointers for an empty range.
            self.intrinsic_void(
                "llvm.memmove.p0.p0.i64",
                &[
                    args[0].clone(),
                    args[1].clone(),
                    word(units),
                    arg(Type::I1, FALSE),
                ],
            );
            None
        } else {
            let inputs: [_; 4] = std::array::from_fn(|i| args[i].1.clone());
            Some((self.compare_bytes(&inputs), paid))
        };
        self.br(join);
        self.block(checked);
        Some((join, result))
    }
}

impl FunctionEmitter<'_> {
    pub(super) fn paired_terminator(
        &mut self,
        block: usize,
        repeats: &paired_work::Repeats,
        cursor: Option<&Value>,
        filled: bool,
    ) -> Result<()> {
        if let Some(&row) = repeats.exits.get(&block)
            && self.inline_repeats()
        {
            self.repeat_exit(block, row, cursor.unwrap());
            return Ok(());
        }
        if let Some(&row) = repeats.latches.get(&block)
            && !self.inline_repeats()
        {
            self.advance_repeat(row, cursor.unwrap(), filled);
        }
        self.term(block)
    }

    fn inline_repeats(&self) -> bool {
        !self.observe_charge
            && !self.test_hooks
            && self.law.is_none()
            && self.module.law_reach.is_none()
            && self.coverage.is_none()
    }

    fn begin_repeat(&mut self, call: &CallSite, cursor: &Value, r: paired_work::Repeat) {
        let join = self.inline_repeats().then(|| {
            let units = self.numeric(r.units);
            let count = self.work_count(&units, &int(r.work.shift), &int(r.work.weight));
            let room = self.step_room(&count);
            self.copy(Local::RepeatPaid(self.row), &Type::I1, &room);
            let n = self.counter();
            let paid = Label::new("repeat_paid", n);
            let checked = Label::new("repeat_checked", n);
            let ready = Label::new("repeat_ready", n);
            self.likely(&room, paid, checked);
            self.block(paid);
            self.step_paid(&count);
            if r.single.is_none() {
                let bound = self.numeric(r.bound);
                self.store(&Type::I64, &bound, &REPEAT_END.into(), 8);
            }
            self.br(ready);
            self.block(checked);
            ready
        });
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
        if let Some(join) = join {
            if r.single.is_none() {
                self.offered_end(r, cursor);
            }
            self.br(join);
            self.block(join);
        }
    }

    // A column offer can end inside an item. Only publish whole items.
    fn offered_end(&mut self, r: paired_work::Repeat, cursor: &Value) {
        let end = self.load(&Type::I64, cursor, 8);
        let count = self.bin(Binary::UDiv, &Type::I64, &end, &int(r.width));
        let initial = self.numeric(r.initial);
        let limit = self.bin(Binary::Add, &Type::I64, &initial, &count);
        self.store(&Type::I64, &limit, &REPEAT_END.into(), 8);
    }

    // The same loop runs to the full bound on a hit and to the offered
    // prefix on a miss. Only a nonempty checked prefix needs settlement.
    fn repeat_exit(&mut self, header: usize, r: paired_work::Repeat, cursor: &Value) {
        let Terminator::Branch { condition, yes, no } = self.body.terminators[header] else {
            unreachable!("verified repeat header")
        };
        let more = self.numeric(condition);
        let more = self.cmp(Predicate::Ne, &Type::I8, &more, &int(0));
        let n = self.counter();
        let done = Label::new("repeat_done", n);
        let settle = Label::new("repeat_settle", n);
        let ready = Label::new("repeat_exit", n);
        let body = self.edge_label(yes);
        let paid = Local::RepeatPaid(r.row).into();
        if r.single.is_some() {
            self.cond(&more, body, done);
            self.block(done);
            self.likely(&paid, ready, settle);
        } else {
            let i = self.numeric(r.index);
            let limit = self.load(&Type::I64, &REPEAT_END.into(), 8);
            let offered = self.cmp(Predicate::Ult, &Type::I64, &i, &limit);
            self.cond(&offered, body, done);
            self.block(done);
            let initial = self.numeric(r.initial);
            let empty = self.cmp(Predicate::Eq, &Type::I64, &i, &initial);
            let finished = self.bin(Binary::Or, &Type::I1, &paid, &empty);
            self.likely(&finished, ready, settle);
        }
        self.block(settle);
        self.settle_repeat(r, cursor);
        if r.single.is_some() {
            self.br(ready);
        } else {
            self.offered_end(r, cursor);
            self.cond(&more, body, ready);
        }
        self.block(ready);
        let exit = self.edge(no);
        self.br(exit);
    }

    fn advance_repeat(&mut self, r: paired_work::Repeat, cursor: &Value, filled: bool) {
        if filled {
            return self.settle_repeat(r, cursor);
        }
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
        self.settle_repeat(r, cursor);
        self.br(resume);
        self.block(resume);
    }

    fn settle_repeat(&mut self, r: paired_work::Repeat, cursor: &Value) {
        let status = self.runtime_bool(
            hirsel_core_work_next,
            &[ptr(CONTEXT), ptr(cursor.clone()), word(int(0))],
            &CallAttrs::default(),
        );
        let failed = self.cmp(Predicate::Ne, &Type::I8, &status, &int(0));
        self.branch_failure(&failed, r.fail, None);
    }
}

impl FunctionEmitter<'_> {
    pub(super) fn emit_fill(
        &mut self,
        block: usize,
        repeat: Option<&paired_work::Repeat>,
        cursor: Option<&Value>,
        fill: Option<hirsel_core_ir::fills::Fill>,
    ) -> Result<bool> {
        if let Some(&repeat) = repeat {
            return self.fill_offer(block, repeat, cursor.unwrap(), fill);
        }
        let Some(fill) = fill else { return Ok(false) };
        self.bulk_fill(fill)?;
        let rows = self.body.blocks[block].insts;
        for row in rows.start..rows.start + rows.len {
            self.ends_after(row as usize);
        }
        Ok(true)
    }

    fn fill_offer(
        &mut self,
        block: usize,
        repeat: paired_work::Repeat,
        cursor: &Value,
        fill: Option<hirsel_core_ir::fills::Fill>,
    ) -> Result<bool> {
        let b = self.body;
        let range = b.blocks[block].insts;
        let [
            prefix @ ..,
            Inst::Store { address, value },
            Inst::IntArith { left: index, .. },
        ] = range.get(&b.insts).unwrap()
        else {
            return Ok(false);
        };
        let Terminator::Jump(back) = b.terminators[block] else {
            return Ok(false);
        };
        let steps = b.addresses[address.index()]
            .steps
            .get(&b.pools.steps)
            .unwrap();
        // The repeat proof supplies the complete extent. Require a single
        // induction variable and no computation of the byte in the latch.
        if repeat.width != 1
            || self.vty(*value) != Ty::Scalar(Scalar::U8)
            || b.edges[back.index()].args.len != 1
            || self.law.is_some()
            || self.module.law_reach.is_some()
            || !(matches!(prefix, [Inst::Address { .. }])
                && matches!(
                    steps,
                    [Step::Field(0), Step::Element(_) | Step::Index(_)]
                        | [Step::Field(0), Step::Deref, Step::Index(_)]
                )
                || fill.is_some_and(|f| {
                    matches!(f.access, hirsel_core_ir::fills::FillAccess::Carrier { .. })
                }))
        {
            return Ok(false);
        }
        let start = self.numeric(*index);
        let initial = self.numeric(repeat.initial);
        // A nonempty one-quantum row has only one possible offer after
        // successful admission, including on an exact window hit.
        let Inst::Call { call } = b.insts[repeat.row] else {
            return Ok(false);
        };
        let [Arg::Value(units), _, _] = b.calls[call.index()].args.get(&b.pools.args).unwrap()
        else {
            return Ok(false);
        };
        let next = if repeat.single.is_none() && self.inline_repeats() {
            self.load(&Type::I64, &REPEAT_END.into(), 8)
        } else {
            let end = match self.constant(*units) {
                Some(n) if n <= hirsel_core_ids::work_steps::table::COPY.quantum() => int(n),
                _ => self.load(&Type::I64, cursor, 8),
            };
            self.bin(Binary::Add, &Type::I64, &initial, &end)
        };
        let bytes = self.bin(Binary::Sub, &Type::I64, &next, &start);
        // Project the last iteration so a failed settlement sees exactly
        // the scalar latch's index, address and successor.
        let last = self.bin(Binary::Sub, &Type::I64, &next, &int(1));
        self.put(*index, &last);
        let row = range.start as usize;
        for (i, inst) in prefix.iter().enumerate() {
            self.inst(inst, row + i)?;
        }
        let p = self.address(*address);
        let delta = self.bin(Binary::Sub, &Type::I64, &start, &last);
        let dest = self.offset_by(&p, &delta);
        let byte = self.numeric(*value);
        self.intrinsic_void(
            "llvm.memset.p0.i64",
            &[
                ptr(dest),
                arg(Type::I8, byte),
                word(bytes),
                arg(Type::I1, FALSE),
            ],
        );
        self.ends_after(row + prefix.len());
        self.put(repeat.next, &next);
        self.ends_after(row + prefix.len() + 1);
        Ok(true)
    }
}

pub(super) struct ByteCopy {
    header: usize,
    counter: AddressId,
    index: ValueId,
    bound: ValueId,
    from: AddressId,
    to: AddressId,
    source: ValueId,
    length: ValueId,
    dest: ValueId,
    capacity: u64,
}

impl FunctionEmitter<'_> {
    pub(super) fn byte_copies(&self) -> std::collections::BTreeMap<usize, ByteCopy> {
        let b = self.body;
        let mut copies = std::collections::BTreeMap::new();
        if self.items.component
            || self.law.is_some()
            || self.module.law_reach.is_some()
            || !b.insts.iter().any(|i| matches!(i, Inst::LoopIteration))
        {
            return copies;
        }
        let mut incoming = vec![0; b.blocks.len()];
        incoming[0] = 1;
        for i in 0..b.blocks.len() {
            for j in liveness::successors(b, i) {
                incoming[j] += 1;
            }
        }
        for inst in &b.insts {
            if let Some(fail) = inst.fail(b) {
                incoming[fail.index()] += 1;
            }
        }
        for header in 0..b.blocks.len() {
            if let Some((store, plan)) = self.byte_copy(header, &incoming) {
                copies.insert(store, plan);
            }
        }
        copies
    }

    fn byte_copy(&self, header: usize, incoming: &[usize]) -> Option<(usize, ByteCopy)> {
        let b = self.body;
        let rows = |i: usize| b.blocks[i].insts.get(&b.insts);
        let edge = |e: EdgeId| b.edges[e.index()].target.index();
        let arm = |i: usize, test: ValueId| {
            let Terminator::Branch { condition, yes, .. } = b.terminators[i] else {
                return None;
            };
            (test == condition).then(|| edge(yes))
        };
        let addr = |a: AddressId| &b.addresses[a.index()];
        let path = |a: AddressId| addr(a).steps.get(&b.pools.steps);
        let [
            Inst::Read {
                result: index,
                address: counter,
                mode: ReadMode::Bits,
            },
            Inst::Compare {
                result: more,
                op: CompareOp::Lt,
                left,
                right: bound,
            },
        ] = rows(header)?
        else {
            return None;
        };
        if index != left
            || self.vty(*index) != Ty::Scalar(Scalar::U64)
            || !matches!(addr(*counter).base, AddressBase::Slot(_))
            || !path(*counter)?.is_empty()
        {
            return None;
        }
        let check = arm(header, *more)?;
        let [
            prefix @ ..,
            Inst::Address { address: raw, .. },
            Inst::Pointer {
                result: ptr,
                address: base,
            },
            Inst::Address { address: len, .. },
            Inst::Read {
                result: length,
                address: read,
                mode: ReadMode::Bits,
            },
            Inst::Compare {
                result: inside,
                op: CompareOp::Lt,
                left: source,
                right,
            },
        ] = rows(check)?
        else {
            return None;
        };
        let store = arm(check, *inside)?;
        let [
            Inst::Address {
                address: carrier, ..
            },
            Inst::Address { address: from, .. },
            Inst::Read {
                result: byte,
                address: input,
                mode: ReadMode::Bits,
            },
            project @ ..,
            Inst::Store { address: to, value },
            Inst::Step { .. },
            Inst::LoopIteration,
        ] = rows(store)?
        else {
            return None;
        };
        let Terminator::Jump(e) = b.terminators[store] else {
            return None;
        };
        let inc = edge(e);
        let [
            Inst::Const {
                result: one,
                bits: 1,
            },
            Inst::IntArith {
                result: next,
                op: ArithOp::Add,
                mode: ArithMode::Wrapping,
                left: prev,
                right: unit,
                flag: None,
            },
            Inst::Store {
                address: slot,
                value: new,
            },
        ] = rows(inc)?
        else {
            return None;
        };
        if !matches!(b.terminators[inc], Terminator::Jump(back) if edge(back)==header)
            || [header, check, store, inc]
                .iter()
                .any(|&i| b.blocks[i].params.len != 0 || (i != header && incoming[i] != 1))
            || next != new
            || slot != counter
            || prev != index
            || one != unit
            || raw != base
            || !matches!(
                addr(*raw).base,
                AddressBase::Value(_) | AddressBase::Slot(_)
            )
            || addr(*raw).ty != addr(*carrier).ty
            || !path(*raw)?.is_empty()
            || len != read
            || length != right
            || addr(*len).base != AddressBase::Address(*raw)
            || path(*len)? != [Step::Field(0), Step::Seq(SeqWord::Len)]
            || addr(*carrier).base != AddressBase::Value(*ptr)
            || !path(*carrier)?.is_empty()
            || addr(*from).base != AddressBase::Address(*carrier)
            || path(*from)? != [Step::Deref, Step::Index(*source)]
            || from != input
            || byte != value
            || self.vty(*byte) != Ty::Scalar(Scalar::U8)
        {
            return None;
        }
        let PlaceTy::Declared(seq) = addr(*raw).ty else {
            return None;
        };
        let [field] = self.module.types[seq.index()].fields(None)? else {
            return None;
        };
        if !matches!(&field.ty, FieldTy::Seq(item) if **item == FieldTy::Scalar(Scalar::U8)) {
            return None;
        }
        let [Step::Field(0), Step::Element(dest)] = path(*to)? else {
            return None;
        };
        // Both the pre-read check and the write must project the same
        // inline array, directly or through one record field.
        let array = |projection: &[Inst]| {
            let [owner @ .., Inst::Address { address, .. }] = projection else {
                return None;
            };
            let AddressBase::Address(a) = addr(*address).base else {
                return None;
            };
            if path(*address)? != [Step::Field(0), Step::Element(*dest)] {
                return None;
            }
            let root = match owner {
                [] => (a, None),
                [
                    Inst::Address { address: f, .. },
                    Inst::Pointer { result, address: p },
                    Inst::Address { address: t, .. },
                ] if f == p
                    && *t == a
                    && path(a)?.is_empty()
                    && addr(a).base == AddressBase::Value(*result) =>
                {
                    let AddressBase::Address(parent) = addr(*f).base else {
                        return None;
                    };
                    let [Step::Field(n)] = path(*f)? else {
                        return None;
                    };
                    (parent, Some(*n))
                }
                _ => return None,
            };
            let PlaceTy::Declared(t) = addr(a).ty else {
                return None;
            };
            let FieldTy::Array(item, n) = &self.module.types[t.index()].fields(None)?.first()?.ty
            else {
                return None;
            };
            (**item == FieldTy::Scalar(Scalar::U8)).then_some((root, *n, *address))
        };
        let (root, capacity, address) = array(project)?;
        if address != *to {
            return None;
        }
        if source != index && dest != index {
            return None;
        }
        let prefix = match prefix {
            [
                Inst::Address { address: field, .. },
                Inst::Read {
                    address,
                    result,
                    mode: ReadMode::Bits,
                },
                Inst::Binary {
                    op: BinaryOp::Add,
                    left,
                    right,
                    result: sum,
                    ..
                },
                rest @ ..,
            ] if address == field
                && result == left
                && right == index
                && sum == dest
                && addr(*field).base == AddressBase::Address(root.0)
                && matches!(path(*field)?, [Step::Field(n)] if root.1.is_some_and(|k| k != *n)) =>
            {
                rest
            }
            [
                Inst::Binary {
                    op: BinaryOp::Add,
                    left,
                    right,
                    result,
                    ..
                },
                rest @ ..,
            ] if left != index && right == index && result == dest => rest,
            rest if dest == index => rest,
            _ => return None,
        };
        let projection = match prefix {
            [
                rest @ ..,
                Inst::Const { result: k, .. },
                Inst::Binary {
                    op: BinaryOp::Sub,
                    left,
                    right,
                    result: d,
                    ..
                },
                Inst::Binary {
                    op: BinaryOp::Add,
                    left: offset,
                    right: i,
                    result,
                    ..
                },
            ] if left != index && right == k && d == offset && i == index && result == source => {
                rest
            }
            [
                rest @ ..,
                Inst::Binary {
                    op: BinaryOp::Add,
                    left,
                    right,
                    result,
                    ..
                },
            ] if left != index && right == index && result == source => rest,
            rest if source == index => rest,
            _ => return None,
        };
        let (checked, n, _) = array(projection)?;
        if checked != root || n != capacity {
            return None;
        }
        let row = b.blocks[store].insts;
        Some((
            row.start as usize + row.len as usize - 3,
            ByteCopy {
                header,
                counter: *counter,
                index: *index,
                bound: *bound,
                from: *from,
                to: *to,
                source: *source,
                length: *length,
                dest: *dest,
                capacity,
            },
        ))
    }

    pub(super) fn copy_if_paid(&mut self, c: &ByteCopy) {
        let index = self.numeric(c.index);
        let bound = self.numeric(c.bound);
        let (count, mut ok) = if self.constant(c.bound).is_some() {
            let first = self.cmp(Predicate::Eq, &Type::I64, &index, &int(0));
            let room = self.step_room(&bound);
            (
                bound.clone(),
                self.bin(Binary::And, &Type::I1, &first, &room),
            )
        } else {
            let count = self.bin(Binary::Sub, &Type::I64, &bound, &index);
            let room = self.step_room(&count);
            (count, room)
        };
        // The current iteration has passed both checks. Subtraction is
        // exact, and fitting the suffix also excludes offset overflow.
        let length = self.numeric(c.length);
        for (limit, at) in [(length, c.source), (int(c.capacity), c.dest)] {
            let start = self.numeric(at);
            let room = self.bin(Binary::Sub, &Type::I64, &limit, &start);
            let fits = self.cmp(Predicate::Uge, &Type::I64, &room, &count);
            ok = self.bin(Binary::And, &Type::I1, &ok, &fits);
        }
        let from = self.address(c.from);
        let to = self.address(c.to);
        let src = self.cast(Cast::PtrToInt, &Type::Ptr, &from, &Type::I64);
        let dst = self.cast(Cast::PtrToInt, &Type::Ptr, &to, &Type::I64);
        for (a, b) in [(&src, &dst), (&dst, &src)] {
            let delta = self.bin(Binary::Sub, &Type::I64, a, b);
            let apart = self.cmp(Predicate::Uge, &Type::I64, &delta, &count);
            ok = self.bin(Binary::And, &Type::I1, &ok, &apart);
        }
        let n = self.counter();
        let bulk = Label::new("copy_paid", n);
        let checked = Label::new("copy_checked", n);
        self.likely(&ok, bulk, checked);
        self.block(bulk);
        self.intrinsic_void(
            "llvm.memcpy.p0.p0.i64",
            &abi::memcpy(&to, &from, count.clone()),
        );
        self.step_paid(&count);
        let counter = self.address(c.counter);
        self.store(&Type::I64, &bound, &counter, 1);
        self.br(Label::block(c.header));
        self.block(checked);
    }
}
