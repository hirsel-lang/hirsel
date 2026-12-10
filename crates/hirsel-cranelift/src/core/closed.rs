//! The closed sequence instructions and `exchange` (normal form 11). A sequence
//! carrier's header holds data, length and capacity at words 0, 1 and 2; a map
//! carrier's holds its entries, `slots` and capacity there, and its elements are
//! entries, of which only the Live ones (`meta` not 0) hold a key and value.
use super::function::Function;
use super::*;
use cranelift_codegen::ir::{Value, condcodes::IntCC};
use hirsel_core_layout::FieldTy;

impl Function<'_, '_, '_> {
    /// Lower `seq.push`, `seq.pop`, `seq.truncate` or `exchange`.
    pub(super) fn closed(&mut self, inst: &Inst) -> Result<()> {
        match *inst {
            Inst::SeqPush { carrier, from } => {
                let stride = self.element(carrier).0;
                let (at, from) = (self.addr(carrier), self.addr(from));
                let len = self.load_word(at, 8);
                let slot = self.element_at(at, len, stride);
                self.copy_bytes(slot, from, stride)?;
                let len = self.b.ins().iadd_imm_s(len, 1);
                self.store_word(at, 8, len);
            }
            Inst::SeqPop { carrier, to } => {
                let stride = self.element(carrier).0;
                let (at, to) = (self.addr(carrier), self.addr(to));
                let len = self.load_word(at, 8);
                let len = self.b.ins().iadd_imm_s(len, -1);
                self.store_word(at, 8, len);
                let slot = self.element_at(at, len, stride);
                self.copy_bytes(to, slot, stride)?;
            }
            Inst::SeqTruncate {
                carrier,
                to,
                ty,
                fail,
            } => {
                let (stride, meta) = self.element(carrier);
                let at = self.addr(carrier);
                let to = self.get(to);
                let old = self.load_word(at, 8);
                self.store_word(at, 8, to);
                if self.layouts[ty.index()].drop.is_some() {
                    let glue = self.glues.drops[ty.index()].expect("a cut row's drop glue");
                    self.cut(at, to, old, (stride, meta), glue, ty, fail)?;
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

    /// The element stride of the sequence or map carrier at `carrier`, and a map
    /// entry's `meta` offset.
    fn element(&self, carrier: c::AddressId) -> (u64, Option<u64>) {
        let place = self.body.addresses[carrier.index()].ty;
        match c::closed_edge(&self.input.types, place) {
            Some(FieldTy::Seq(item)) => (
                hirsel_core_layout::field_size(&self.input.types, self.layouts, item).0,
                None,
            ),
            Some(FieldTy::Map(k, v)) => {
                let e = hirsel_core_layout::map_entry(&self.input.types, self.layouts, k, v);
                (e.stride, Some(e.meta))
            }
            _ => unreachable!("wf: a closed instruction names a sequence or map carrier"),
        }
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

    /// Drop the cut elements `[to, old)` in ascending order, skipping a map's
    /// Vacant entries (`meta` at its offset is 0). A failed drop still cleans the
    /// rest, then the merged status takes `fail` (FAIL-12).
    #[allow(clippy::too_many_arguments)]
    fn cut(
        &mut self,
        at: Value,
        to: Value,
        old: Value,
        (stride, meta): (u64, Option<u64>),
        glue: cranelift_module::FuncId,
        t: c::TypeId,
        fail: Option<c::BlockId>,
    ) -> Result<()> {
        let mechanical = self.failures.drop_is_mechanical(t);
        let data = self.load_word(at, 0);
        let site = self.site()?;
        let glue = self.calls.reference(self.object, &mut self.b, glue);
        let (head, body, step, done) = (
            self.b.create_block(),
            self.b.create_block(),
            self.b.create_block(),
            self.b.create_block(),
        );
        self.b.append_block_param(head, types::I64);
        self.b.append_block_param(head, types::I8);
        self.b.append_block_param(step, types::I8);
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
        if let Some(meta) = meta {
            let live = self.b.create_block();
            let m = self.load_word(elem, meta as usize);
            self.b.ins().brif(m, live, &[], step, &[failed.into()]);
            self.b.switch_to_block(live);
        }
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
        self.b.ins().jump(step, &[failed.into()]);
        self.b.switch_to_block(step);
        let failed = self.b.block_params(step)[0];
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
