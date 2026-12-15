//! PACK-12 fused scope rows: the first row of a group makes one runtime call
//! for the whole group, and the group's later rows take their results from it.
use super::{function::Function, *};
use cranelift_codegen::ir::{StackSlot, StackSlotData, StackSlotKind, Value, condcodes::IntCC};
use hirsel_core_ir::contain::{Operand, Plan};
use std::collections::HashMap;

const P: Ty = RAW_PTR;
const U: Ty = Ty::Scalar(Scalar::U64);

pub(super) struct State {
    pub(super) plan: Plan,
    pub row: usize,
    entered: HashMap<usize, (Value, Value)>,
    leave_credit: Option<StackSlot>,
    /// Each lexical step scope's bound record, by the row that opens it.
    bounds: HashMap<usize, StackSlot>,
}

impl State {
    pub fn new(body: &Body, omitted: &c::byte_scopes::NativeRows) -> Self {
        let plan = hirsel_core_ir::contain::plan(body, &|row| omitted.contains(row), &|_| false);
        Self {
            plan,
            row: 0,
            entered: HashMap::new(),
            leave_credit: None,
            bounds: HashMap::new(),
        }
    }
}

impl Function<'_, '_, '_> {
    pub fn open_leave_credit(&mut self) {
        if self.contain.plan.left.is_empty() {
            return;
        }
        let slot =
            self.b
                .create_sized_stack_slot(StackSlotData::new(StackSlotKind::ExplicitSlot, 8, 3));
        let zero = self.b.ins().iconst(types::I64, 0);
        self.b.ins().stack_store(types::I64, zero, slot, 0);
        self.contain.leave_credit = Some(slot);
    }
    /// The frame slot where the runtime keeps the bound record of the step
    /// scope that `row` opens. It is frame storage, so it stays valid until the
    /// scope's leave or catch row, on every path.
    pub fn bound_slot(&mut self, row: usize) -> Value {
        let slot = *self.contain.bounds.entry(row).or_insert_with(|| {
            self.b.create_sized_stack_slot(StackSlotData::new(
                StackSlotKind::ExplicitSlot,
                hirsel_core_layout::steps::BOUND_SLOT_BYTES as u32,
                hirsel_core_layout::steps::BOUND_SLOT_ALIGN.trailing_zeros() as u8,
            ))
        });
        self.b.ins().stack_addr(types::I64, slot, 0)
    }
    pub fn entered_by_first(&self) -> Option<(Value, Value)> {
        let first = self.contain.plan.entered.get(&self.contain.row)?;
        Some(self.contain.entered[first])
    }
    pub fn contain_operand(&mut self, operand: Operand) -> Value {
        match operand {
            Operand::Value(value) => self.get(value),
            Operand::Const(bits) => self.b.ins().iconst(types::I64, bits as i64),
        }
    }
    /// Make both enters of the group this row starts. `step_row` is the step
    /// bound's row, whose source position the runtime reports.
    pub fn contain_enter(
        &mut self,
        order: i64,
        operand: Value,
        steps: Value,
        step_row: usize,
    ) -> Result<(Value, Value)> {
        let anchor = self.anchor;
        self.anchor = self.body.inst_anchors.get(step_row).copied().flatten();
        let site = self.site();
        self.anchor = anchor;
        let site = site?;
        let bound = self.bound_slot(step_row);
        let order = self.b.ins().iconst(types::I64, order);
        let values = self.ctx_call(
            hirsel_core_contain_enter,
            &[P, P, U, U, U, U],
            &[U, U],
            &[bound, order, operand, steps, site],
        )?;
        let made = (values[0], values[1]);
        self.contain.entered.insert(self.contain.row, made);
        Ok(made)
    }
    pub fn fused_limit_enter(
        &mut self,
        admitted: ValueId,
        available: ValueId,
        bytes: Value,
    ) -> Result<bool> {
        let (ok, room) = if let Some((made, room)) = self.entered_by_first() {
            (self.b.ins().icmp_imm_s(IntCC::Equal, made, 2), room)
        } else if let Some(enter) = self.contain.plan.enters.get(&self.contain.row).copied() {
            let steps = self.contain_operand(enter.operand);
            let (made, room) = self.contain_enter(0, bytes, steps, enter.second)?;
            (self.b.ins().icmp_imm_s(IntCC::NotEqual, made, 0), room)
        } else {
            return Ok(false);
        };
        self.set(admitted, ok);
        self.set(available, room);
        Ok(true)
    }
    pub fn fused_step_enter(&mut self, call: &CallSite, steps: Value) -> Result<bool> {
        let ok = if let Some((made, _)) = self.entered_by_first() {
            self.b.ins().icmp_imm_s(IntCC::Equal, made, 2)
        } else if let Some(enter) = self.contain.plan.enters.get(&self.contain.row).copied() {
            let bytes = self.contain_operand(enter.operand);
            let (made, _) = self.contain_enter(1, bytes, steps, self.contain.row)?;
            self.b.ins().icmp_imm_s(IntCC::NotEqual, made, 0)
        } else {
            return Ok(false);
        };
        let &[admitted, at] = call.results.get(&self.body.pools.values).unwrap() else {
            unreachable!("a step enter reports admission and site")
        };
        self.set(admitted, ok);
        let site = self.site()?;
        self.set(at, site);
        Ok(true)
    }
    /// Lower a leave row whose own runtime entry is `name`. A group's first
    /// row leaves for every row of the group and records how many; each later
    /// row then spends one, and calls for itself only when reached another way.
    pub fn leave(&mut self, name: native_import::Symbol) -> Result<()> {
        if self
            .contain
            .plan
            .prepared_leaves
            .contains(&self.contain.row)
        {
            let layers = self.b.ins().iconst(types::I64, 0x42);
            self.ctx_call(hirsel_core_contain_leave, &[P, U], &[], &[layers])?;
            return Ok(());
        }
        if let Some(&layers) = self.contain.plan.leaves.get(&self.contain.row) {
            let slot = self.contain.leave_credit.unwrap();
            let word = self.b.ins().iconst(types::I64, layers as i64);
            self.ctx_call(hirsel_core_contain_leave, &[P, U], &[], &[word])?;
            let covered = self
                .b
                .ins()
                .iconst(types::I64, Plan::covered(layers) as i64);
            self.b.ins().stack_store(types::I64, covered, slot, 0);
            return Ok(());
        }
        if !self.contain.plan.left.contains(&self.contain.row) {
            if name == hirsel_core_limit_exit {
                self.limit_exit_fast()?;
            } else {
                self.ctx_call(name, &[P], &[], &[])?;
            }
            return Ok(());
        }
        let slot = self.contain.leave_credit.unwrap();
        let credit = self.b.ins().stack_load(types::I64, types::I64, slot, 0);
        let (covered, own, done) = (
            self.b.create_block(),
            self.b.create_block(),
            self.b.create_block(),
        );
        self.b.ins().brif(credit, covered, &[], own, &[]);
        self.b.switch_to_block(covered);
        let rest = self.b.ins().iadd_imm_s(credit, -1);
        self.b.ins().stack_store(types::I64, rest, slot, 0);
        self.b.ins().jump(done, &[]);
        self.b.switch_to_block(own);
        if name == hirsel_core_limit_exit {
            self.limit_exit_fast()?;
        } else {
            self.ctx_call(name, &[P], &[], &[])?;
        }
        self.b.ins().jump(done, &[]);
        self.b.switch_to_block(done);
        Ok(())
    }
}
