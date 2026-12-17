//! An unscheduled stream lends a signed window from its unsigned allowance.
//! A refused row does not spend the unadmitted remainder.
use super::*;
use frame::release_zstd as z;

pub(super) const STEP: &str = "release_zstd_step";
pub(super) const ROOM: &str = "release_zstd_step_room";
pub(super) const PAID: &str = "release_zstd_step_paid";

// The body can pass the context to a local service but must never
// address its fields, even when the ordinary task would inline a check.
impl function::Function<'_, '_, '_> {
    pub(in crate::core) fn component_step(&mut self, fail: Option<BlockId>) -> Result<()> {
        let f = self.ctx();
        let status = self
            .calls
            .c_named(self.object, &mut self.b, STEP, None, &[P], &[K], &[f])?[0];
        self.call_failure(status, fail)
    }
    pub(in crate::core) fn component_room(&mut self, n: Value) -> Result<Value> {
        let f = self.ctx();
        Ok(self
            .calls
            .c_named(self.object, &mut self.b, ROOM, None, &[P, U], &[B], &[f, n])?[0])
    }
    pub(in crate::core) fn component_paid(&mut self, n: Value) -> Result<()> {
        let f = self.ctx();
        self.calls
            .c_named(self.object, &mut self.b, PAID, None, &[P, U], &[], &[f, n])?;
        Ok(())
    }
}

impl Service<'_, '_, '_> {
    pub(super) fn room(&mut self) {
        let window = self.word(self.args[0], z::WINDOW);
        let fits = self
            .b
            .ins()
            .icmp(IntCC::UnsignedLessThan, self.args[1], window);
        self.ret(&[fits]);
    }
    pub(super) fn paid(&mut self) {
        let window = self.word(self.args[0], z::WINDOW);
        let after = self.b.ins().isub(window, self.args[1]);
        self.put(after, self.args[0], z::WINDOW);
        self.ret(&[]);
    }

    pub(super) fn lend(&mut self, f: Value, remaining: Value) {
        let max = self.b.ins().iconst(types::I64, i64::MAX);
        let window = self.b.ins().umin(remaining, max);
        let reserve = self.b.ins().isub(remaining, window);
        self.put(window, f, z::WINDOW);
        self.put(reserve, f, z::RESERVE);
    }

    pub(super) fn remaining(&mut self, f: Value) -> Value {
        let reserve = self.word(f, z::RESERVE);
        let window = self.word(f, z::WINDOW);
        self.b.ins().iadd(reserve, window)
    }

    pub(super) fn debit(&mut self, source: bool) {
        let f = self.args[0];
        let count = if source {
            self.icon(1)
        } else {
            let [_, units, shift, weight, _] = self.args[..] else {
                unreachable!("the closed service signature was checked before emission")
            };
            // Work::steps, including the masked shift and saturated weight.
            let shift = self.b.ins().band_imm_s(shift, 63);
            let one = self.icon(1);
            let quantum = self.b.ins().ishl(one, shift);
            let mask = self.b.ins().iadd_imm_s(quantum, -1);
            let low = self.b.ins().band(units, mask);
            let carry = self.b.ins().icmp_imm_s(IntCC::NotEqual, low, 0);
            let carry = self.b.ins().uextend(types::I64, carry);
            let whole = self.b.ins().ushr(units, shift);
            let bulk = self.b.ins().iadd(whole, carry);
            let (total, overflow) = self.b.ins().uadd_overflow(bulk, weight);
            let max = self.icon(u64::MAX);
            self.b.ins().select(overflow, max, total)
        };
        let window = self.word(f, z::WINDOW);
        let fits = self.b.ins().icmp(IntCC::UnsignedLessThan, count, window);
        let hit = self.b.create_block();
        let miss = self.b.create_block();
        self.b.ins().brif(fits, hit, &[], miss, &[]);
        self.b.switch_to_block(hit);
        let after = self.b.ins().isub(window, count);
        self.put(after, f, z::WINDOW);
        self.answer(0);
        self.b.switch_to_block(miss);
        let left = self.remaining(f);
        let short = self.b.ins().icmp(IntCC::UnsignedLessThan, left, count);
        let refused = self.b.create_block();
        let paid = self.b.create_block();
        self.b.ins().brif(short, refused, &[], paid, &[]);
        self.b.switch_to_block(refused);
        self.status(f, z::WORK_LIMIT);
        self.answer(1);
        self.b.switch_to_block(paid);
        let next = self.b.ins().isub(left, count);
        self.lend(f, next);
        self.answer(0);
    }
}
