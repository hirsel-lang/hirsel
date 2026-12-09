//! The closed sequence instructions and `exchange` (normal form 11). A sequence
//! carrier's header holds data, length and capacity at bytes 0, 8 and 16.
use super::*;
use hirsel_core_layout::{FieldTy, field_size};

impl FunctionEmitter<'_> {
    /// Lower `seq.push`, `seq.pop`, `seq.truncate` or `exchange`.
    pub(super) fn closed(&mut self, inst: &Inst) {
        let i64 = Type::I64;
        match *inst {
            Inst::SeqPush { carrier, from } => {
                let (_, stride) = self.element(carrier);
                let (at, from) = (self.address(carrier), self.address(from));
                let len_at = self.offset(&at, 8);
                let len = self.load(&i64, &len_at, 8);
                let slot = self.element_at(&at, &len, stride);
                self.copy_bytes(&slot, &from, stride);
                let len = self.bin(Binary::Add, &i64, &len, &int(1));
                self.store(&i64, &len, &len_at, 8);
            }
            Inst::SeqPop { carrier, to } => {
                let (_, stride) = self.element(carrier);
                let (at, to) = (self.address(carrier), self.address(to));
                let len_at = self.offset(&at, 8);
                let len = self.load(&i64, &len_at, 8);
                let len = self.bin(Binary::Sub, &i64, &len, &int(1));
                self.store(&i64, &len, &len_at, 8);
                let slot = self.element_at(&at, &len, stride);
                self.copy_bytes(&to, &slot, stride);
            }
            Inst::SeqTruncate { carrier, to, fail } => {
                let (elem, stride) = self.element(carrier);
                let at = self.address(carrier);
                let to = self.numeric(to);
                let len_at = self.offset(&at, 8);
                let old = self.load(&i64, &len_at, 8);
                self.store(&i64, &to, &len_at, 8);
                match elem {
                    FieldTy::Inline(t) if self.recipes[t.index()].drop.is_some() => {
                        self.cut(&at, &to, &old, stride, TypeId(t.0), fail);
                    }
                    FieldTy::Inline(_) | FieldTy::Scalar(_) | FieldTy::Vector(_) => {}
                    _ => unreachable!("wf: seq.truncate cuts rows or words"),
                }
            }
            Inst::Exchange { a, b } => {
                let size = place_size(self.module, self.recipes, self.body.addresses[a.index()].ty);
                let (a, b) = (self.address(a), self.address(b));
                let tmp = self.temp(Type::bytes(size));
                self.copy_bytes(&tmp, &a, size);
                self.copy_bytes(&a, &b, size);
                self.copy_bytes(&b, &tmp, size);
            }
            _ => unreachable!("not a closed instruction"),
        }
    }

    /// The element edge and stride of the sequence carrier at `carrier`.
    fn element(&self, carrier: AddressId) -> (FieldTy, u64) {
        let place = self.body.addresses[carrier.index()].ty;
        let Some(FieldTy::Seq(item)) = hirsel_core_ir::sequence_edge(&self.module.types, place)
        else {
            unreachable!("wf: a closed instruction names a sequence carrier")
        };
        let stride = field_size(&self.module.types, self.recipes, item).0;
        ((**item).clone(), stride)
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

    /// Drop the cut elements `[to, old)` of row type `t` in ascending order. A
    /// failed drop still cleans the rest, then the merged status takes `fail`
    /// (FAIL-12).
    fn cut(
        &mut self,
        at: &Value,
        to: &Value,
        old: &Value,
        stride: u64,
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
        let (head, body, done) = (
            Label::new("cut_head", label),
            Label::new("cut_body", label),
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
