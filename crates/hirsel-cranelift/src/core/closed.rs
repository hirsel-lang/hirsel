//! The closed sequence instructions and `exchange` (normal form 11). A sequence
//! carrier's header holds data, length and capacity at words 0, 1 and 2.
use super::function::Function;
use super::*;
use cranelift_codegen::ir::{Value, condcodes::IntCC};
use hirsel_core_layout::FieldTy;

impl Function<'_, '_, '_> {
    /// Lower `seq.push`, `seq.pop`, `seq.truncate` or `exchange`.
    pub(super) fn closed(&mut self, inst: &Inst) -> Result<()> {
        match *inst {
            Inst::SeqPush { carrier, from } => {
                let stride = self.element(carrier).1;
                let (at, from) = (self.addr(carrier), self.addr(from));
                let len = self.load_word(at, 8);
                let slot = self.element_at(at, len, stride);
                self.copy_bytes(slot, from, stride)?;
                let len = self.b.ins().iadd_imm_s(len, 1);
                self.store_word(at, 8, len);
            }
            Inst::SeqPop { carrier, to } => {
                let stride = self.element(carrier).1;
                let (at, to) = (self.addr(carrier), self.addr(to));
                let len = self.load_word(at, 8);
                let len = self.b.ins().iadd_imm_s(len, -1);
                self.store_word(at, 8, len);
                let slot = self.element_at(at, len, stride);
                self.copy_bytes(to, slot, stride)?;
            }
            Inst::SeqTruncate { carrier, to, fail } => {
                let (elem, stride) = self.element(carrier);
                let at = self.addr(carrier);
                let to = self.get(to);
                let old = self.load_word(at, 8);
                self.store_word(at, 8, to);
                let glue = match elem {
                    FieldTy::Inline(t) if self.layouts[t.index()].drop.is_some() => {
                        let glue = self.glues.drops[t.index()].expect("a cut row's drop glue");
                        Some((glue, c::TypeId(t.0)))
                    }
                    FieldTy::Inline(_) => None,
                    FieldTy::Scalar(_) | FieldTy::Vector(_) => None,
                    _ => unreachable!("wf: seq.truncate cuts rows or words"),
                };
                if let Some((glue, t)) = glue {
                    self.cut(at, to, old, stride, glue, t, fail)?;
                }
            }
            Inst::Exchange { a, b } => {
                use cranelift_codegen::ir::{StackSlotData, StackSlotKind};
                let ty = self.body.addresses[a.index()].ty;
                let size = super::place::storage(self.input, self.layouts, ty)?.0;
                let (a, b) = (self.addr(a), self.addr(b));
                let slot = self.b.create_sized_stack_slot(StackSlotData::new(
                    StackSlotKind::ExplicitSlot,
                    size as u32,
                    3,
                ));
                let tmp = self.b.ins().stack_addr(types::I64, slot, 0);
                self.copy_bytes(tmp, a, size)?;
                self.copy_bytes(a, b, size)?;
                self.copy_bytes(b, tmp, size)?;
            }
            _ => unreachable!("not a closed instruction"),
        }
        Ok(())
    }

    /// The element edge and stride of the sequence carrier at `carrier`.
    fn element(&self, carrier: c::AddressId) -> (FieldTy, u64) {
        let edge = c::sequence_edge(&self.input.types, self.body.addresses[carrier.index()].ty);
        let Some(FieldTy::Seq(item)) = edge else {
            unreachable!("wf: a closed instruction names a sequence carrier")
        };
        let stride = hirsel_core_layout::field_size(&self.input.types, self.layouts, item).0;
        ((**item).clone(), stride)
    }

    /// The address of element `index` of the carrier whose header is at `at`.
    fn element_at(&mut self, at: Value, index: Value, stride: u64) -> Value {
        let data = self.load_word(at, 0);
        let off = self.b.ins().imul_imm_s(index, stride as i64);
        self.b.ins().iadd(data, off)
    }

    /// Copy `bytes` bytes between two places that do not overlap.
    fn copy_bytes(&mut self, to: Value, from: Value, bytes: u64) -> Result<()> {
        let n = self.b.ins().iconst(types::I64, bytes as i64);
        if !self.small_copy(to, from, n) {
            let (p, u) = (RAW_PTR, Ty::Scalar(Scalar::U64));
            self.c_call(native_import::memmove, &[p, p, u], &[p], &[to, from, n])?;
        }
        Ok(())
    }

    /// Drop the cut elements `[to, old)` in ascending order. A failed drop still
    /// cleans the rest, then the merged status takes `fail` (FAIL-12).
    #[allow(clippy::too_many_arguments)]
    fn cut(
        &mut self,
        at: Value,
        to: Value,
        old: Value,
        stride: u64,
        glue: cranelift_module::FuncId,
        t: c::TypeId,
        fail: Option<c::BlockId>,
    ) -> Result<()> {
        let mechanical = self.failures.drop_is_mechanical(t);
        let data = self.load_word(at, 0);
        let site = self.site()?;
        let glue = self.calls.reference(self.object, &mut self.b, glue);
        let (head, body, done) = (
            self.b.create_block(),
            self.b.create_block(),
            self.b.create_block(),
        );
        self.b.append_block_param(head, types::I64);
        self.b.append_block_param(head, types::I8);
        self.b.append_block_param(done, types::I8);
        let ok = self.b.ins().iconst(types::I8, 0);
        self.b.ins().jump(head, &[to.into(), ok.into()]);
        self.b.switch_to_block(head);
        let [i, failed] = [self.b.block_params(head)[0], self.b.block_params(head)[1]];
        let more = self.b.ins().icmp(IntCC::UnsignedLessThan, i, old);
        self.b.ins().brif(more, body, &[], done, &[failed.into()]);
        self.b.switch_to_block(body);
        let off = self.b.ins().imul_imm_s(i, stride as i64);
        let elem = self.b.ins().iadd(data, off);
        let call = self.b.ins().call(glue, &[elem, site]);
        let failed = if mechanical {
            failed
        } else {
            let status = self.b.inst_results(call)[0];
            let status = match self.b.func.dfg.value_type(status) {
                types::I8 => status,
                _ => self.b.ins().ireduce(types::I8, status),
            };
            self.b.ins().bor(failed, status)
        };
        let next = self.b.ins().iadd_imm_s(i, 1);
        self.b.ins().jump(head, &[next.into(), failed.into()]);
        self.b.switch_to_block(done);
        if !mechanical {
            let failed = self.b.block_params(done)[0];
            self.call_failure(failed, fail)?;
        }
        Ok(())
    }
}
