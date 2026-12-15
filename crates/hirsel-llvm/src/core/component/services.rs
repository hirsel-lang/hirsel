use super::*;

impl FunctionEmitter<'_> {
    pub(super) fn word(&mut self, t: &Type, base: &Value, at: u64) -> Value {
        let address = self.offset(base, at);
        self.load(t, &address, 1)
    }

    pub(super) fn put(&mut self, t: &Type, value: &Value, base: &Value, at: u64) {
        let address = self.offset(base, at);
        self.store(t, value, &address, 1);
    }

    /// Record `code` as the call's status unless one is already recorded:
    /// the first refusal is the call's.
    pub(super) fn sticky(&mut self, frame: &Value, code: i128) {
        let at = self.offset(frame, frame::STATUS);
        let before = self.load(&Type::I8, &at, 1);
        let first = self.cmp(Predicate::Eq, &Type::I8, &before, &int(0));
        let after = self.select(&Type::I8, &first, &int(code), &before);
        self.store(&Type::I8, &after, &at, 1);
    }

    /// Answer the result with `value` and do nothing else.
    pub(super) fn answer(&mut self, result: &Type, value: i128) {
        if result.is_void() {
            self.ret_void();
        } else {
            self.ret(result, &int(value));
        }
    }

    /// Return a block to the host with the size its charge allocated.
    pub(super) fn release_block(&mut self, frame: &Value, pointer: &Value, charge: &Value) {
        let n = self.counter();
        let call = Label::new("component_free", n);
        let done = Label::new("component_freed", n);
        let present = self.cmp(Predicate::Ne, &Type::I64, charge, &int(0));
        self.cond(&present, call, done);
        self.block(call);
        let state = self.word(&Type::Ptr, frame, frame::STATE);
        self.call_c_symbol(
            FREE,
            &[],
            &[
                ptr(state),
                ptr(pointer.clone()),
                word(charge.clone()),
                word(int(frame::ALIGN)),
            ],
        );
        self.br(done);
        self.block(done);
    }

    /// `memcmp(a, b, len)`: the order of the first differing byte, -1, 0 or 1.
    pub(super) fn compare_service(&mut self) {
        let p = |i: usize| Value::Local(Local::Param(i));
        let (a, b, len) = (p(0), p(1), p(2));
        let (i8, i32, i64) = (Type::I8, Type::I32, Type::I64);
        let at = self.temp(i64.clone());
        self.store(&i64, &int(0), &at, 8);
        let n = self.counter();
        let [head, body, differ, equal] =
            ["head", "body", "differ", "equal"].map(|name| Label::new(name, n));
        self.br(head);
        self.block(head);
        let i = self.load(&i64, &at, 8);
        let more = self.cmp(Predicate::Ult, &i64, &i, &len);
        self.cond(&more, body, equal);
        self.block(body);
        let x = self.offset_by(&a, &i);
        let x = self.load(&i8, &x, 1);
        let y = self.offset_by(&b, &i);
        let y = self.load(&i8, &y, 1);
        let next = self.bin(Binary::Add, &i64, &i, &int(1));
        self.store(&i64, &next, &at, 8);
        let same = self.cmp(Predicate::Eq, &i8, &x, &y);
        self.cond(&same, head, differ);
        self.block(differ);
        let less = self.cmp(Predicate::Ult, &i8, &x, &y);
        let order = self.select(&i32, &less, &int(-1), &int(1));
        self.ret(&i32, &order);
        self.block(equal);
        self.ret(&i32, &int(0));
    }

    /// `hirsel_core_alloc(sret, ctx, reserved, bytes, align, charge,
    /// overflow, kind)`: a block of exactly its charge from the host; null
    /// on refusal, with the status recorded.
    pub(super) fn alloc_service(&mut self) {
        let p = |i: usize| Value::Local(Local::Param(i));
        let (grant, frame, bytes, align, charge, overflow) = (p(0), p(1), p(3), p(4), p(5), p(6));
        let i64 = Type::I64;
        let result = self.temp(Type::Ptr);
        let out = self.temp(Type::Ptr);
        let labels = [
            "host", "fault", "sized", "fits", "call", "taken", "empty", "done",
        ];
        let n = self.counter();
        let [host, fault, sized, fits, call, taken, empty, done] =
            labels.map(|name| Label::new(name, n));
        self.cond(&overflow, host, sized);
        self.block(sized);
        let wide = self.cmp(Predicate::Ugt, &i64, &bytes, &charge);
        let aligned = self.cmp(Predicate::Ugt, &i64, &align, &int(frame::ALIGN));
        let bad = self.bin(Binary::Or, &Type::I1, &wide, &aligned);
        self.cond(&bad, fault, fits);
        self.block(fits);
        let present = self.cmp(Predicate::Ne, &i64, &charge, &int(0));
        self.cond(&present, call, empty);
        self.block(empty);
        self.store(&Type::Ptr, &Value::IntToPtr(frame::ALIGN), &result, 8);
        self.br(done);
        self.block(call);
        let state = self.word(&Type::Ptr, &frame, frame::STATE);
        let refused = self.call_c_symbol(
            ALLOC,
            &[U8],
            &[
                ptr(state),
                word(charge.clone()),
                word(int(frame::ALIGN)),
                ptr(out.clone()),
            ],
        );
        let granted = self.cmp(Predicate::Eq, &Type::I8, &refused[0], &int(0));
        self.cond(&granted, taken, host);
        self.block(taken);
        let pointer = self.load(&Type::Ptr, &out, 8);
        self.store(&Type::Ptr, &pointer, &result, 8);
        self.br(done);
        self.block(host);
        self.sticky(&frame, HOST_MEMORY);
        self.store(&Type::Ptr, &Value::Null, &result, 8);
        self.br(done);
        self.block(fault);
        self.sticky(&frame, FAULT);
        self.store(&Type::Ptr, &Value::Null, &result, 8);
        self.br(done);
        self.block(done);
        let pointer = self.load(&Type::Ptr, &result, 8);
        self.put(&Type::Ptr, &pointer, &grant, 0);
        self.put(&i64, &charge, &grant, 8);
        self.put(&i64, &int(0), &grant, 16);
        self.ret_void();
    }

    /// `hirsel_core_release_buffer(ctx, buffer, charge, carrier, recipe,
    /// site) -> failed`: clean the buffer's elements with its recipe, depth
    /// first through the buffers they stage, freeing each once its recipe
    /// finishes. At most `depth` buffers are suspended at once.
    pub(super) fn release_service(&mut self, depth: u64, result: &Type) -> Result<()> {
        let p = |i: usize| Value::Local(Local::Param(i));
        let (frame, buffer, charge, carrier, recipe, site) = (p(0), p(1), p(2), p(3), p(4), p(5));
        let i64 = Type::I64;
        let bytes = depth
            .checked_mul(frame::SLOT_BYTES)
            .filter(|&bytes| bytes <= frame::FRAME_CEILING)
            .ok_or_else(|| refusal("the closed component's drain does not fit a frame".into()))?;
        let slots = self.temp(Type::bytes(bytes.max(8)));
        let list = self.temp(Type::bytes(frame::WORKLIST_BYTES));
        let top_at = self.temp(i64.clone());
        for at in (0..frame::WORKLIST_BYTES).step_by(8) {
            self.put(&i64, &int(0), &list, at);
        }
        self.put(&i64, &site, &list, memory_layout::WORKLIST_SITE as u64);
        self.put(&Type::Ptr, &buffer, &slots, frame::SLOT_BASE);
        self.put(&Type::Ptr, &carrier, &slots, frame::SLOT_PAYLOAD);
        self.put(&Type::Ptr, &recipe, &slots, frame::SLOT_RECIPE);
        self.put(&i64, &int(0), &slots, frame::SLOT_CURSOR);
        self.put(&i64, &charge, &slots, frame::SLOT_SIZE);
        self.store(&i64, &int(1), &top_at, 8);
        let labels = [
            "head", "run", "finished", "yielded", "staged", "push", "fault", "done",
        ];
        let n = self.counter();
        let [head, run, finished, yielded, staged, push, fault, done] =
            labels.map(|name| Label::new(name, n));
        self.br(head);

        self.block(head);
        let top = self.load(&i64, &top_at, 8);
        let more = self.cmp(Predicate::Ne, &i64, &top, &int(0));
        self.cond(&more, run, done);

        self.block(run);
        let index = self.bin(Binary::Sub, &i64, &top, &int(1));
        let offset = self.bin(Binary::Mul, &i64, &index, &int(frame::SLOT_BYTES));
        let slot = self.offset_by(&slots, &offset);
        let code = self.word(&Type::Ptr, &slot, frame::SLOT_RECIPE);
        let payload = self.word(&Type::Ptr, &slot, frame::SLOT_PAYLOAD);
        let cursor = self.offset(&slot, frame::SLOT_CURSOR);
        let complete = self.call(
            &cleanup::step_signature(),
            &code,
            &[frame.clone(), payload, cursor, list.clone()],
            &CallAttrs::default(),
        );
        self.cond(&complete, finished, yielded);

        self.block(finished);
        let base = self.word(&Type::Ptr, &slot, frame::SLOT_BASE);
        let size = self.word(&i64, &slot, frame::SLOT_SIZE);
        self.release_block(&frame, &base, &size);
        self.store(&i64, &index, &top_at, 8);
        self.br(head);

        self.block(yielded);
        let node = self.word(&Type::Ptr, &list, memory_layout::WORKLIST_NODE as u64);
        let idle = self.cmp(Predicate::Eq, &Type::Ptr, &node, &Value::Null);
        self.cond(&idle, head, staged);

        self.block(staged);
        let descriptor = self.word(&i64, &list, memory_layout::WORKLIST_DESCRIPTOR as u64);
        let full = self.cmp(Predicate::Uge, &i64, &top, &int(depth));
        let refused = self.cmp(Predicate::Ne, &i64, &descriptor, &int(0));
        let refused = self.bin(Binary::Or, &Type::I1, &full, &refused);
        self.cond(&refused, fault, push);

        self.block(push);
        let offset = self.bin(Binary::Mul, &i64, &top, &int(frame::SLOT_BYTES));
        let slot = self.offset_by(&slots, &offset);
        let staged_payload = self.word(&Type::Ptr, &list, frame::WORKLIST_PAYLOAD);
        let staged_recipe = self.word(&Type::Ptr, &list, frame::WORKLIST_RECIPE);
        let staged_charge = self.word(&i64, &list, frame::WORKLIST_CHARGE);
        self.put(&Type::Ptr, &node, &slot, frame::SLOT_BASE);
        self.put(&Type::Ptr, &staged_payload, &slot, frame::SLOT_PAYLOAD);
        self.put(&Type::Ptr, &staged_recipe, &slot, frame::SLOT_RECIPE);
        self.put(&i64, &int(0), &slot, frame::SLOT_CURSOR);
        self.put(&i64, &staged_charge, &slot, frame::SLOT_SIZE);
        self.put(
            &Type::Ptr,
            &Value::Null,
            &list,
            memory_layout::WORKLIST_NODE as u64,
        );
        let deeper = self.bin(Binary::Add, &i64, &top, &int(1));
        self.store(&i64, &deeper, &top_at, 8);
        self.br(head);

        // The blocks still suspended stay with the host, which frees every
        // block of a refused call.
        self.block(fault);
        self.sticky(&frame, FAULT);
        self.answer(result, 1);

        self.block(done);
        let failed = self.word(&Type::I8, &list, memory_layout::WORKLIST_FAILED as u64);
        if *result == Type::I8 {
            self.ret(result, &failed);
        } else {
            let failed = self.cmp(Predicate::Ne, &Type::I8, &failed, &int(0));
            self.ret(result, &failed);
        }
        Ok(())
    }
}
