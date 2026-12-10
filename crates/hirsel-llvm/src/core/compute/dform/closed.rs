//! The closed sequence instructions and `exchange` (normal form 11) over wasm32
//! memory. A sequence carrier's header holds its data address (an `i32`), its
//! length and its capacity at bytes 0, 8 and 16; a map carrier's holds its
//! entries, `slots` and capacity there, and its elements are entries, of which
//! only the Live ones (`meta` not 0) hold a key and value.

use super::*;

/// The entry place `exchange` swaps through, sized to the body's largest exchange.
const EXCHANGE: Local = Local::Named("exchange");
/// A cut's next element and its merged drop failure.
const CUT_INDEX: Local = Local::Named("cut_index");
const CUT_FAILED: Local = Local::Named("cut_failed");

impl Dfn<'_, '_> {
    /// The entry places the body's closed instructions use.
    pub(super) fn closed_places(&mut self) -> Lower<()> {
        let body = self.body;
        let mut exchange = 0;
        for inst in &body.insts {
            if let Inst::Exchange { a, .. } = *inst {
                exchange = exchange.max(self.place(body.addresses[a.index()].ty)?.0);
            }
        }
        if exchange != 0 {
            self.code.sink.alloca(EXCHANGE, &Type::bytes(exchange), 16);
        }
        if body
            .insts
            .iter()
            .any(|i| matches!(i, Inst::SeqTruncate { .. }))
        {
            self.code.sink.alloca(CUT_INDEX, &Type::I64, 8);
            self.code.sink.alloca(CUT_FAILED, &Type::I32, 4);
        }
        Ok(())
    }

    /// Lower `seq.push`, `seq.pop`, `seq.truncate` or `exchange`.
    pub(super) fn closed(&mut self, inst: &Inst) -> Lower<()> {
        let i64 = Type::I64;
        match *inst {
            Inst::SeqPush { carrier, from } => {
                let stride = self.seq_stride(carrier).0;
                let at = self.addr(carrier);
                let len_at = self.offset_word(&at, 8);
                let len = self.load_at(&i64, &len_at, 8);
                let slot = self.element_at(&at, &len, stride);
                let from = self.addr(from);
                self.move_bytes(&slot, &from, stride);
                let len = self.bin(Binary::Add, &i64, &len, &int(1));
                self.store_at(&i64, &len, &len_at, 8);
            }
            Inst::SeqPop { carrier, to } => {
                let stride = self.seq_stride(carrier).0;
                let at = self.addr(carrier);
                let len_at = self.offset_word(&at, 8);
                let len = self.load_at(&i64, &len_at, 8);
                let len = self.bin(Binary::Sub, &i64, &len, &int(1));
                self.store_at(&i64, &len, &len_at, 8);
                let slot = self.element_at(&at, &len, stride);
                let to = self.addr(to);
                self.move_bytes(&to, &slot, stride);
            }
            Inst::SeqTruncate {
                carrier, to, fail, ..
            } => {
                let at = self.addr(carrier);
                let to = self.word(to);
                let len_at = self.offset_word(&at, 8);
                let old = self.load_at(&i64, &len_at, 8);
                self.store_at(&i64, &to, &len_at, 8);
                if let Some(t) = hirsel_core_ir::cut_row(inst)
                    && needs_drop(self.module(), self.input.recipes, t)
                {
                    if self.plan.classes.hook_drops.contains(&(self.f, self.at)) {
                        let element = crate::core::compute::drop::cut_element(
                            self.module(),
                            &self.plan.classes,
                            t,
                        );
                        let data = self.data(&at);
                        self.hook_cut(element, data, (to, old), t, fail);
                    } else {
                        let stride = self.seq_stride(carrier);
                        self.cut(&at, &to, &old, stride, t, fail);
                    }
                }
            }
            Inst::Exchange { a, b } => {
                let size = self.place(self.body.addresses[a.index()].ty)?.0;
                if size == 0 {
                    return Ok(());
                }
                let (a, b) = (self.addr(a), self.addr(b));
                let (a, b) = (self.checked(&a, size), self.checked(&b, size));
                let temp: Value = EXCHANGE.into();
                self.memmove(&temp, &a, size);
                self.memmove(&a, &b, size);
                self.memmove(&b, &temp, size);
            }
            _ => unreachable!("not a closed instruction"),
        }
        Ok(())
    }

    /// The wasm32 stride of the elements of the sequence or map carrier at
    /// `carrier`, and a map entry's `meta` offset.
    fn seq_stride(&self, carrier: AddressId) -> (u64, Option<u64>) {
        let place = self.body.addresses[carrier.index()].ty;
        let types = &self.module().types;
        match hirsel_core_ir::closed_edge(types, place) {
            Some(FieldTy::Seq(item)) => (
                PHYSICAL
                    .held_size(types, self.input.recipes, Repr::Own, item)
                    .0,
                None,
            ),
            Some(FieldTy::Map(k, v)) => {
                let e = PHYSICAL.map_entry(types, self.input.recipes, k, v);
                (e.stride, Some(e.meta))
            }
            _ => unreachable!("wf: a closed instruction names a sequence or map carrier"),
        }
    }

    /// The carrier at `at`'s data address.
    fn data(&mut self, at: &Value) -> Value {
        let data = self.load_at(&Type::I32, at, 4);
        self.zext(&Type::I32, &data, &Type::I64)
    }

    /// The address of element `index` of the carrier at `at`.
    fn element_at(&mut self, at: &Value, index: &Value, stride: u64) -> Value {
        let data = self.data(at);
        let off = self.bin(Binary::Mul, &Type::I64, index, &int(stride));
        self.bin(Binary::Add, &Type::I64, &data, &off)
    }

    /// Copy `bytes` bytes from address `from` to address `to`, each tested (W9).
    fn move_bytes(&mut self, to: &Value, from: &Value, bytes: u64) {
        let to = self.checked(to, bytes);
        let from = self.checked(from, bytes);
        self.memmove(&to, &from, bytes);
    }

    fn memmove(&mut self, to: &Value, from: &Value, bytes: u64) {
        self.intrinsic(
            "llvm.memmove.p0.p0.i32",
            Type::Void,
            &[
                ptr(to.clone()),
                ptr(from.clone()),
                arg(Type::I32, int(bytes)),
                arg(Type::I1, FALSE),
            ],
        );
    }

    /// Drop the cut elements `[to, old)` of row `t` in ascending order, skipping a
    /// map's Vacant entries (`meta` 0). A failed drop still cleans the rest, then
    /// the merged failure takes `fail` (FAIL-12).
    fn cut(
        &mut self,
        at: &Value,
        to: &Value,
        old: &Value,
        (stride, meta): (u64, Option<u64>),
        t: TypeId,
        fail: Option<BlockId>,
    ) {
        let (i64, i32) = (Type::I64, Type::I32);
        let data = self.data(at);
        let (index, failed): (Value, Value) = (CUT_INDEX.into(), CUT_FAILED.into());
        self.store(&i64, to, &index, 8);
        self.store(&i32, &int(0), &failed, 4);
        let (head, body, live, step, done) = (
            self.label("cut_head"),
            self.label("cut_body"),
            self.label("cut_live"),
            self.label("cut_step"),
            self.label("cut_done"),
        );
        self.br(head);
        self.block(head);
        let i = self.load(&i64, &index, 8);
        let more = self.cmp(Predicate::Ult, &i64, &i, old);
        self.cond(&more, body, done);
        self.block(body);
        let off = self.bin(Binary::Mul, &i64, &i, &int(stride));
        let element = self.bin(Binary::Add, &i64, &data, &off);
        match meta {
            Some(meta) => {
                let m = self.offset_word(&element, meta);
                let m = self.load_at(&i64, &m, 8);
                let held = self.cmp(Predicate::Ne, &i64, &m, &int(0));
                self.cond(&held, live, step);
            }
            None => self.br(live),
        }
        self.block(live);
        let site = self.site.clone();
        self.rt(
            "hirsel_rt_drop",
            &[
                (element, i64.clone()),
                (int(t.0), i32.clone()),
                (site, i64.clone()),
            ],
        );
        self.stop_test();
        let p = self.code.invocation(compute_rt::INVOCATION_FAILED);
        let now = self.load(&i32, &p, 4);
        let before = self.load(&i32, &failed, 4);
        let merged = self.bin(Binary::Or, &i32, &before, &now);
        self.store(&i32, &merged, &failed, 4);
        self.br(step);
        self.block(step);
        let next = self.bin(Binary::Add, &i64, &i, &int(1));
        self.store(&i64, &next, &index, 8);
        self.br(head);
        self.block(done);
        if !self.input.failures.drop_is_mechanical(t) {
            let merged = self.load(&i32, &failed, 4);
            let p = self.code.invocation(compute_rt::INVOCATION_FAILED);
            self.store(&i32, &merged, &p, 4);
            let flag = self.cmp(Predicate::Ne, &i32, &merged, &int(0));
            self.branch_failure(&flag, fail, None);
        }
    }
}
