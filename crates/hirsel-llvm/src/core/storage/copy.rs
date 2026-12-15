//! `copy`: its two ranges may overlap (`Inst::Copy`), so every piece of a
//! split copy is loaded before any is stored, and any other copy is a memmove.
use super::*;

impl FunctionEmitter<'_> {
    pub(super) fn copy_byte_count(&mut self, place: PlaceTy, len: CopyLen) -> Value {
        match len {
            CopyLen::Whole => int(self.place_layout(place).0),
            CopyLen::Elements(n) => {
                let stride = self.place_layout(place).0;
                let count = self.numeric(n);
                if stride == 1 {
                    count
                } else {
                    self.bin(Binary::Mul, &Type::I64, &count, &int(stride))
                }
            }
            CopyLen::Bytes(bytes) => self.numeric(bytes),
        }
    }

    pub(super) fn copy_places(&mut self, to: AddressId, from: AddressId, len: CopyLen) {
        let sig = self
            .function
            .map(|f| &self.module.signatures[self.module.functions[f.index()].signature.index()]);
        let to_ty = self.body.addresses[to.index()].ty;
        let length = match len {
            CopyLen::Whole => Some(self.place_layout(to_ty).0),
            CopyLen::Elements(n) => {
                self.constants[n.index()].map(|k| k.wrapping_mul(self.place_layout(to_ty).0))
            }
            CopyLen::Bytes(bytes) => self.constants[bytes.index()],
        };
        // Even a zero-length memmove would make a local slot address-taken.
        if length == Some(0) {
            return;
        }
        let pieces = hirsel_core_ir::native_layout::copies::split(
            self.module,
            self.recipes,
            self.body,
            sig,
            to,
            from,
            len,
        );
        let scopes = self.access_facts(&[to, from]);
        let to = self.address(to);
        let from = self.address(from);
        let pieces = match (pieces, length) {
            (Some(split), _) => Some((split.pieces, split.align)),
            // A small copy of no known row: 8, 4, 2 and 1 byte pieces, which
            // LLVM emits without a library call.
            (None, Some(n @ 1..=16)) => {
                let mut pieces = Vec::new();
                let mut at = 0;
                while at < n {
                    let width = [8, 4, 2, 1].into_iter().find(|w| n - at >= *w).unwrap_or(1);
                    pieces.push((at, width));
                    at += width;
                }
                Some((pieces, 1))
            }
            _ => None,
        };
        let Some((pieces, align)) = pieces else {
            let n = self.copy_byte_count(to_ty, len);
            self.intrinsic_void_with_attrs(
                "llvm.memmove.p0.p0.i64",
                &[ptr(to), ptr(from), word(n), arg(Type::I1, FALSE)],
                &CallAttrs {
                    scopes,
                    ..CallAttrs::default()
                },
            );
            return;
        };
        let mut loaded = Vec::with_capacity(pieces.len());
        for (at, width) in pieces {
            let ty = Type::Int(8 * width as u32);
            let memory = Memory {
                align: width.min(align) as u32,
                scopes: scopes.clone(),
                ..Memory::default()
            };
            let src = self.offset(&from, at);
            let value = self.load_with(&ty, &src, &memory);
            loaded.push((ty, value, at, memory));
        }
        for (ty, value, at, memory) in loaded {
            let dst = self.offset(&to, at);
            self.store_with(&ty, &value, &dst, &memory);
        }
    }
}
