//! The closed sequence instructions and `exchange` (normal form 11). A sequence
//! carrier's header holds data, length and capacity at bytes 0, 8 and 16; a map
//! carrier's holds its entries, `slots` and capacity there, and its elements are
//! entries, of which only the Live ones (`meta` not 0) hold a key and value.
use super::*;
use hirsel_core_layout::{FieldTy, field_size, map_entry};

impl FunctionEmitter<'_> {
    /// Lower `seq.push`, `seq.pop`, `seq.truncate` or `exchange`.
    pub(super) fn closed(&mut self, inst: &Inst) {
        let i64 = Type::I64;
        match *inst {
            Inst::SeqPush { carrier, from } => {
                let (stride, _) = self.element(carrier);
                let (at, from) = (self.address(carrier), self.address(from));
                let len_at = self.offset(&at, 8);
                let len = self.load(&i64, &len_at, 8);
                let slot = self.element_at(&at, &len, stride);
                self.copy_bytes(&slot, &from, stride);
                let len = self.bin(Binary::Add, &i64, &len, &int(1));
                self.store(&i64, &len, &len_at, 8);
            }
            Inst::SeqPop { carrier, to } => {
                let (stride, _) = self.element(carrier);
                let (at, to) = (self.address(carrier), self.address(to));
                let len_at = self.offset(&at, 8);
                let len = self.load(&i64, &len_at, 8);
                let len = self.bin(Binary::Sub, &i64, &len, &int(1));
                self.store(&i64, &len, &len_at, 8);
                let slot = self.element_at(&at, &len, stride);
                self.copy_bytes(&to, &slot, stride);
            }
            Inst::SeqTruncate {
                carrier,
                to,
                ty,
                fail,
            } => {
                let element = self.element(carrier);
                let at = self.address(carrier);
                let to = self.numeric(to);
                let len_at = self.offset(&at, 8);
                let old = self.load(&i64, &len_at, 8);
                self.store(&i64, &to, &len_at, 8);
                if self.recipes[ty.index()].drop.is_some() {
                    self.cut(&at, &to, &old, element, ty, fail);
                }
            }
            Inst::Exchange { a, b } => {
                let size = place_size(self.module, self.recipes, self.body.addresses[a.index()].ty);
                let (a, b) = (self.address(a), self.address(b));
                let tmp = self.temp(Type::bytes(size));
                self.intrinsic_void("llvm.lifetime.start.p0", &[ptr(tmp.clone())]);
                self.copy_bytes(&tmp, &a, size);
                self.copy_bytes(&a, &b, size);
                self.copy_bytes(&b, &tmp, size);
                self.intrinsic_void("llvm.lifetime.end.p0", &[ptr(tmp)]);
            }
            _ => unreachable!("not a closed instruction"),
        }
    }

    /// The element stride of the sequence or map carrier at `carrier`, and a map
    /// entry's `meta` offset.
    fn element(&self, carrier: AddressId) -> (u64, Option<u64>) {
        let place = self.body.addresses[carrier.index()].ty;
        match hirsel_core_ir::closed_edge(&self.module.types, place) {
            Some(FieldTy::Seq(item)) => {
                (field_size(&self.module.types, self.recipes, item).0, None)
            }
            Some(FieldTy::Map(k, v)) => {
                let e = map_entry(&self.module.types, self.recipes, k, v);
                (e.stride, Some(e.meta))
            }
            _ => unreachable!("wf: a closed instruction names a sequence or map carrier"),
        }
    }

    /// The address of element `index` of the carrier whose header is at `at`.
    fn element_at(&mut self, at: &Value, index: &Value, stride: u64) -> Value {
        let data = self.load(&Type::Ptr, at, 8);
        let off = self.bin(Binary::Mul, &Type::I64, index, &int(stride));
        self.offset_by(&data, &off)
    }

    /// Copy `bytes` bytes between two places that do not overlap.
    fn copy_bytes(&mut self, to: &Value, from: &Value, bytes: u64) {
        self.intrinsic_void(
            "llvm.memcpy.p0.p0.i64",
            &[
                ptr(to.clone()),
                ptr(from.clone()),
                word(int(bytes)),
                arg(Type::I1, FALSE),
            ],
        );
    }

    /// Drop the cut elements `[to, old)` of row type `t` in ascending order,
    /// skipping a map's Vacant entries (`meta` 0). A failed drop still cleans the
    /// rest, then the merged status takes `fail` (FAIL-12).
    fn cut(
        &mut self,
        at: &Value,
        to: &Value,
        old: &Value,
        (stride, meta): (u64, Option<u64>),
        t: TypeId,
        fail: Option<BlockId>,
    ) {
        let (i64, i8) = (Type::I64, Type::I8);
        let data = self.load(&Type::Ptr, at, 8);
        let index = self.temp(Type::I64);
        self.store(&i64, to, &index, 0);
        let failed = self.temp(Type::I8);
        self.store(&i8, &int(0), &failed, 0);
        let label = self.counter();
        let (head, body, live, step, done) = (
            Label::new("cut_head", label),
            Label::new("cut_body", label),
            Label::new("cut_live", label),
            Label::new("cut_step", label),
            Label::new("cut_done", label),
        );
        self.br(head);
        self.block(head);
        let i = self.load(&i64, &index, 0);
        let more = self.cmp(Predicate::Ult, &i64, &i, old);
        self.cond(&more, body, done);
        self.block(body);
        let off = self.bin(Binary::Mul, &i64, &i, &int(stride));
        let element = self.offset_by(&data, &off);
        match meta {
            Some(meta) => {
                let m = self.offset(&element, meta);
                let m = self.load(&i64, &m, 8);
                let held = self.cmp(Predicate::Ne, &i64, &m, &int(0));
                self.cond(&held, live, step);
            }
            None => self.br(live),
        }
        self.block(live);
        let site = self.site_word();
        let status = self.call(
            &super::cleanup::drop_signature(),
            &Value::global(format!("core_drop_{}", t.0)),
            &[element, site],
            &CallAttrs::default(),
        );
        let before = self.load(&i8, &failed, 0);
        let after = self.bin(Binary::Or, &i8, &before, &status);
        self.store(&i8, &after, &failed, 0);
        self.br(step);
        self.block(step);
        let next = self.bin(Binary::Add, &i64, &i, &int(1));
        self.store(&i64, &next, &index, 0);
        self.br(head);
        self.block(done);
        if !self.failures.drop_is_mechanical(t) {
            let status = self.load(&i8, &failed, 0);
            let status = self.cmp(Predicate::Ne, &i8, &status, &int(0));
            self.branch_failure(&status, fail, None);
        }
    }
}
