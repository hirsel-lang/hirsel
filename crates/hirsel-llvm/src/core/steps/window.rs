//! Only the closed data_decode/1 component sets `items.component`. It returns
//! its step count to the caller and has no task window. Ordinary tasks,
//! including host callbacks from contained code, use the checks below.
use super::*;

impl FunctionEmitter<'_> {
    pub(in crate::core) fn step(&mut self, fail: Option<BlockId>) {
        if self.items.component {
            return;
        }
        if self.unchecked_steps {
            self.step_paid(&int(1));
            return;
        }
        let counter = self.step_counter();
        let before = self.load_steps(&counter);
        let after = self.bin(Binary::Sub, &Type::I64, &before, &int(1));
        self.store_steps(&after, &counter);
        let positive = self.cmp(Predicate::Sgt, &Type::I64, &after, &int(0));
        let n = self.counter();
        let ready = Label::new("step_ready", n);
        let slow = Label::new("step_out", n);
        self.likely(&positive, ready, slow);
        self.block(slow);
        let site = self.site_word();
        let status = self.runtime_bool(
            hirsel_core_step_out,
            &[ptr(CONTEXT), word(site)],
            &CallAttrs {
                cold: true,
                ..CallAttrs::default()
            },
        );
        let failed = self.cmp(Predicate::Ne, &Type::I8, &status, &int(0));
        self.branch_failure(&failed, fail, None);
        self.br(ready);
        self.block(ready);
    }
    pub(in crate::core) fn step_counter(&mut self) -> Value {
        self.step_counter
            .clone()
            .unwrap_or_else(|| self.offset(&CONTEXT, memory_layout::CONTEXT_STEPS as u64))
    }
    pub(in crate::core) fn flush_steps(&mut self) {
        if let Some(counter) = self.step_counter.clone() {
            let value = self.load_steps(&counter);
            let context = self.offset(&CONTEXT, memory_layout::CONTEXT_STEPS as u64);
            self.store_steps(&value, &context);
        }
    }
    pub(in crate::core) fn reload_steps(&mut self) {
        if let Some(counter) = self.step_counter.clone() {
            let context = self.offset(&CONTEXT, memory_layout::CONTEXT_STEPS as u64);
            let value = self.load_steps(&context);
            self.store_steps(&value, &counter);
        }
    }
    pub(in crate::core) fn step_paid(&mut self, count: &Value) {
        if self.items.component {
            return;
        }
        let counter = self.step_counter();
        let before = self.load_steps(&counter);
        let after = self.bin(Binary::Sub, &Type::I64, &before, count);
        self.store_steps(&after, &counter);
    }
    /// Whether more than `count` steps fit in the window. The test is
    /// `window > count` with the window on the left, the one comparison the
    /// step-tree prepay pass accepts. The window ends at or before the next
    /// turn point. Reject dynamic counts with the sign bit set.
    pub(in crate::core) fn step_room(&mut self, count: &Value) -> Value {
        if self.items.component {
            return true.into();
        }
        let counter = self.step_counter();
        let window = self.load_steps(&counter);
        let fits = self.cmp(Predicate::Sgt, &Type::I64, &window, count);
        if matches!(count, Value::Int(known) if *known >= 0) {
            return fits;
        }
        let counted = self.cmp(Predicate::Sge, &Type::I64, count, &int(0));
        self.bin(Binary::And, &Type::I1, &counted, &fits)
    }
    pub(in crate::core) fn step_paid_row(&mut self, count: &Value) -> Vec<Value> {
        self.step_paid(count);
        vec![]
    }
    pub(in crate::core) fn step_room_row(&mut self, count: &Value) -> Vec<Value> {
        let room = self.step_room(count);
        vec![self.zext(&Type::I1, &room, &Type::I8)]
    }
    pub(in crate::core) fn work_count(
        &mut self,
        units: &Value,
        shift: &Value,
        weight: &Value,
    ) -> Value {
        match (units, shift, weight) {
            (&Value::Int(u), &Value::Int(s), &Value::Int(w)) => {
                let work = hirsel_core_ids::work_steps::Work::from_operands(s as u64, w as u64);
                int(work.steps(u as u64))
            }
            _ => {
                let bulk = match *shift {
                    Value::Int(s) => {
                        let s = (s as u64) & 63;
                        if s == 0 {
                            units.clone()
                        } else {
                            let q = self.bin(Binary::LShr, &Type::I64, units, &int(s));
                            let mask = (1u64 << s) - 1;
                            let rem = self.bin(Binary::And, &Type::I64, units, &int(mask));
                            let nz = self.cmp(Predicate::Ne, &Type::I64, &rem, &int(0));
                            let extra = self.zext(&Type::I1, &nz, &Type::I64);
                            self.bin(Binary::Add, &Type::I64, &q, &extra)
                        }
                    }
                    _ => {
                        let s = self.bin(Binary::And, &Type::I64, shift, &int(63));
                        let q = self.bin(Binary::LShr, &Type::I64, units, &s);
                        let quantum = self.bin(Binary::Shl, &Type::I64, &int(1), &s);
                        let mask = self.bin(Binary::Sub, &Type::I64, &quantum, &int(1));
                        let rem = self.bin(Binary::And, &Type::I64, units, &mask);
                        let nz = self.cmp(Predicate::Ne, &Type::I64, &rem, &int(0));
                        let extra = self.zext(&Type::I1, &nz, &Type::I64);
                        self.bin(Binary::Add, &Type::I64, &q, &extra)
                    }
                };
                if matches!(weight, Value::Int(0)) {
                    bulk
                } else {
                    self.intrinsic(
                        "llvm.uadd.sat.i64",
                        Type::I64,
                        &[word(bulk), word(weight.clone())],
                    )
                }
            }
        }
    }

    /// Debit inline only when the work fits strictly inside the window.
    /// Equality must reach the runtime for a turn point or account redraw.
    pub(in crate::core) fn work_steps(
        &mut self,
        units: &Value,
        shift: &Value,
        weight: &Value,
        fail: Option<BlockId>,
    ) {
        if self.items.component {
            return;
        }
        let count = self.work_count(units, shift, weight);
        if matches!(count, Value::Int(n) if n as u64 >= memory_layout::STEP_SLICE as u64) {
            return self.work_steps_slow(units, shift, weight, fail);
        }
        let counter = self.step_counter();
        let window = self.load_steps(&counter);
        let room = self.cmp(Predicate::Sgt, &Type::I64, &window, &count);
        let fast = if matches!(count, Value::Int(_)) {
            room
        } else {
            let slice = int(i128::from(memory_layout::STEP_SLICE));
            let small = self.cmp(Predicate::Ult, &Type::I64, &count, &slice);
            self.bin(Binary::And, &Type::I1, &small, &room)
        };
        let n = self.counter();
        let fast_block = Label::new("work_steps_fast", n);
        let slow_block = Label::new("work_steps_slow", n);
        let ready_block = Label::new("work_steps_ready", n);
        self.likely(&fast, fast_block, slow_block);
        self.block(fast_block);
        let dec = self.bin(Binary::Sub, &Type::I64, &window, &count);
        self.store_steps(&dec, &counter);
        self.br(ready_block);
        self.block(slow_block);
        self.work_steps_slow(units, shift, weight, fail);
        self.br(ready_block);
        self.block(ready_block);
    }

    fn work_steps_slow(
        &mut self,
        units: &Value,
        shift: &Value,
        weight: &Value,
        fail: Option<BlockId>,
    ) {
        let site = self.site_word();
        let status = self.runtime_bool(
            hirsel_core_work_steps,
            &[
                ptr(CONTEXT),
                word(units.clone()),
                word(shift.clone()),
                word(weight.clone()),
                word(site),
            ],
            &CallAttrs {
                cold: true,
                ..CallAttrs::default()
            },
        );
        let failed = self.cmp(Predicate::Ne, &Type::I8, &status, &int(0));
        self.branch_failure(&failed, fail, None);
    }
}
