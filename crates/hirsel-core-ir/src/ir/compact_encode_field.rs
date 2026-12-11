use super::*;

impl FastVec<'_> {
    pub(super) fn field_ty(&mut self, f: &FieldTy) {
        self.ensure(15);
        match f {
            FieldTy::Scalar(s) => {
                self.u8_u(0);
                self.scalar_u(*s);
            }
            FieldTy::Vector(v) => {
                self.u8_u(1);
                self.vector_u(*v);
            }
            FieldTy::Inline(id) => {
                self.u8_u(2);
                self.var_u32_u(id.0);
            }
            FieldTy::Box(id) => {
                self.u8_u(3);
                self.var_u32_u(id.0);
            }
            FieldTy::Seq(inner) => {
                self.u8_u(4);
                self.field_ty(inner);
            }
            FieldTy::Columns(inner) => {
                self.u8_u(5);
                self.field_ty(inner);
            }
            FieldTy::Rc(id) => {
                self.u8_u(6);
                self.var_u32_u(id.0);
            }
            FieldTy::Arc(id) => {
                self.u8_u(7);
                self.var_u32_u(id.0);
            }
            FieldTy::RegionRef(id) => {
                self.u8_u(8);
                self.var_u32_u(id.0);
            }
            FieldTy::Array(inner, n) => {
                self.u8_u(9);
                self.field_ty(inner);
                self.ensure(9);
                self.var_u64_u(*n);
            }
            FieldTy::Fn(sig) => {
                self.u8_u(10);
                self.var_u32_u(sig.0);
            }
            FieldTy::OwnFn(sig) => {
                self.u8_u(11);
                self.var_u32_u(sig.0);
            }
            FieldTy::ScopedFn(sig) => {
                self.u8_u(12);
                self.var_u32_u(sig.0);
            }
            FieldTy::View(inner) => {
                self.u8_u(13);
                self.field_ty(inner);
            }
            FieldTy::SealedBuilder(inner) => {
                self.u8_u(32);
                self.field_ty(inner);
            }
            FieldTy::Mut(inner) => {
                self.u8_u(30);
                self.field_ty(inner);
            }
            FieldTy::Handle(h) => {
                self.u8_u(14);
                self.u8_u(*h as u8);
            }
            FieldTy::Map(k, v) => {
                self.u8_u(15);
                self.field_ty(k);
                self.field_ty(v);
            }
            FieldTy::Text => self.u8_u(16),
            FieldTy::FixedSpan(inner) => {
                self.u8_u(17);
                self.field_ty(inner);
            }
            FieldTy::SeqSpan(inner) => {
                self.u8_u(18);
                self.field_ty(inner);
            }
            FieldTy::IndexedSpan(inner) => {
                self.u8_u(19);
                self.field_ty(inner);
            }
            FieldTy::Link(id) => {
                self.u8_u(20);
                self.var_u32_u(id.0);
            }
            FieldTy::Locator(inner) => {
                self.u8_u(21);
                self.field_ty(inner);
            }
            FieldTy::FrozenBytes => self.u8_u(22),
            FieldTy::Shared(id) => {
                self.u8_u(23);
                self.var_u32_u(id.0);
            }
            FieldTy::Dest => self.u8_u(24),
            FieldTy::Writer => self.u8_u(25),
            FieldTy::Code(sig) => {
                self.u8_u(26);
                self.var_u32_u(sig.0);
            }
            FieldTy::Ptr(pt) => {
                self.u8_u(27);
                self.var_u32_u(pt.0);
            }
            FieldTy::BorrowMut(pt) => {
                self.u8_u(31);
                self.var_u32_u(pt.0);
            }
            FieldTy::Descriptor(sig) => {
                self.u8_u(28);
                self.var_u32_u(sig.0);
            }
            FieldTy::CodeSlot(sig) => {
                self.u8_u(29);
                self.var_u32_u(sig.0);
            }
        }
    }
}
