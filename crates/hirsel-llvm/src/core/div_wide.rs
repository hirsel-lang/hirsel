//! `int.div_wide`'s general divisor on x86-64: one 128-by-64-bit `divq`, as Go's
//! amd64 `bits.Div64` intrinsic. `div_wide` calls `div_wide_general` only after
//! refusing `hi >= divisor`, so the divisor is nonzero and the quotient fits a
//! word: the instruction never faults. Every other target, and Eval and
//! Cranelift, run the portable body.
use super::*;

/// Whether `definition` is the general divide and `arch` divides 128 by 64 bits
/// in one instruction.
pub(super) fn native(arch: hirsel_core_layout::Arch, definition: &str) -> bool {
    definition == "core@1/int/div_wide_general"
        && match arch {
            hirsel_core_layout::Arch::X86_64 => true,
            hirsel_core_layout::Arch::Aarch64 => false,
        }
}

impl FunctionEmitter<'_> {
    /// Emits the whole function: parameters `hi`, `lo`, `divisor`.
    pub(super) fn div_wide_divq(&mut self, dest: bool) {
        // The replaced body's stack slots are never allocated, so returns end
        // no slot lifetimes and need no shared exit.
        self.scoped = hirsel_core_ir::extent::ScopedSlots::none(self.body.slots.len());
        let [hi, lo, divisor] = [0, 1, 2].map(|i| Value::Local(Local::Param(i)));
        // Three compile-time operands fold through the 128-bit division, which
        // InstCombine evaluates. Otherwise LowerConstantIntrinsics takes the
        // `divq` arm at every optimization level before instruction selection,
        // so the 128-bit division never reaches code or a runtime helper.
        let known = [&hi, &lo, &divisor]
            .map(|v| self.intrinsic("llvm.is.constant.i64", Type::I1, &[word(v.clone())]));
        let both = self.bin(Binary::And, &Type::I1, &known[0], &known[1]);
        let constant = self.bin(Binary::And, &Type::I1, &both, &known[2]);
        let (fold, native) = (Label::plain("divq.fold"), Label::plain("divq.native"));
        self.cond(&constant, fold, native);

        self.block(fold);
        let wide = Type::Int(128);
        let high = self.zext(&Type::I64, &hi, &wide);
        let high = self.bin(Binary::Shl, &wide, &high, &int(64));
        let low = self.zext(&Type::I64, &lo, &wide);
        let numerator = self.bin(Binary::Or, &wide, &high, &low);
        let by = self.zext(&Type::I64, &divisor, &wide);
        let folded = [Binary::UDiv, Binary::URem].map(|op| {
            let v = self.bin(op, &wide, &numerator, &by);
            self.cast(Cast::Trunc, &wide, &v, &Type::I64)
        });
        self.div_wide_return(dest, &folded);

        // `divq` takes the numerator in rdx:rax and leaves the quotient in rax
        // and the remainder in rdx.
        self.block(native);
        let pair = Type::structure([Type::I64, Type::I64]);
        let result = self.emit(Operation::Call(
            &FnSig::plain(pair.clone(), [Type::I64, Type::I64, Type::I64]),
            &Value::InlineAsm("divq $4", "={rax},={rdx},0,1,r,~{flags}", false),
            &[lo, hi, divisor],
            &CallAttrs::default(),
        ));
        let divided = [
            self.extract(&pair, &result, 0),
            self.extract(&pair, &result, 1),
        ];
        self.div_wide_return(dest, &divided);
        self.sink.end_function();
    }

    fn div_wide_return(&mut self, dest: bool, values: &[Value; 2]) {
        if dest && self.abi.record.is_none() {
            let place = Value::Local(Local::DEST);
            for (offset, value) in [0, 8].into_iter().zip(values) {
                let at = self.offset(&place, offset);
                self.store(&Type::I64, value, &at, 8);
            }
            self.return_values(&[]);
        } else {
            self.return_values(values);
        }
    }
}
