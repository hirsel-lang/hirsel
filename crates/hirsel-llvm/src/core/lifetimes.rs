use super::*;
impl FunctionEmitter<'_> {
    pub(super) fn enter_block(&mut self, block: usize) {
        self.live = Some(self.scoped.may_live_at(block));
        let ends = self.scoped.ends_at_entry(block);
        for slot in 0..self.scoped.slots.len() {
            if ends[slot / 64] & (1 << (slot % 64)) != 0 {
                self.end_slot(slot);
            }
        }
    }

    pub(super) fn end_slot(&mut self, slot: usize) {
        if !self.scoped.slots[slot] {
            return;
        }
        let (word, bit) = (slot / 64, 1u64 << (slot % 64));
        if let Some(live) = self.live.as_mut() {
            if live[word] & bit == 0 {
                return;
            }
            live[word] &= !bit;
        }
        let home = Value::from(Local::Slot(slot));
        self.intrinsic_void("llvm.lifetime.end.p0", &[ptr(home)]);
    }

    pub(super) fn inst(&mut self, inst: &Inst, index: usize) -> Result<()> {
        self.inst_body(inst, index)?;
        self.ends_after(index);
        Ok(())
    }

    pub(super) fn ends_after(&mut self, index: usize) {
        let ends: Vec<usize> = self.scoped.ends_after(index).collect();
        for slot in ends {
            self.end_slot(slot);
        }
    }
}
