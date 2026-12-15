use super::*;

const BYTE_WORDS_MAX: u64 = 256;

impl Derive<'_> {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn equal_array(
        &mut self,
        c: &mut Code,
        op: KeyOp,
        item: &FieldTy,
        a: AddressId,
        b: AddressId,
        len: u64,
        no: BlockId,
    ) -> Result<(), &'static str> {
        if !byte_words_fit(item, len) {
            return self.equal_sequence(c, op, item, a, b, false, Some(len), no);
        }
        let width = byte_width(len);
        let mut diff = None;
        for (at, width) in byte_words(len) {
            let x = byte_word(c, a, at, width, false);
            let y = byte_word(c, b, at, width, false);
            let d = word_binary(c, width, BinaryOp::BitXor, x, y);
            diff = Some(match diff {
                Some(acc) => word_binary(c, width, BinaryOp::BitOr, acc, d),
                None => d,
            });
        }
        if let Some(diff) = diff {
            let zero = c.typed_constant(width, 0);
            let on = c.compare(CompareOp::Eq, diff, zero);
            c.require(on, no);
        }
        Ok(())
    }

    pub(super) fn order_array(
        &mut self,
        c: &mut Code,
        item: &FieldTy,
        [a, b]: [AddressId; 2],
        len: u64,
        different: BlockId,
    ) -> Result<(), &'static str> {
        if !byte_words_fit(item, len) {
            return self.order_sequence(c, item, [a, b], false, Some(len), different);
        }
        for (at, width) in byte_words(len) {
            let x = byte_word(c, a, at, width, true);
            let y = byte_word(c, b, at, width, true);
            self.order_scalars(c, x, y, different);
        }
        Ok(())
    }
}

fn byte_words_fit(item: &FieldTy, len: u64) -> bool {
    *item == FieldTy::Scalar(Scalar::U8) && len <= BYTE_WORDS_MAX
}

fn byte_width(len: u64) -> Scalar {
    match len {
        8.. => Scalar::U64,
        4.. => Scalar::U32,
        2.. => Scalar::U16,
        _ => Scalar::U8,
    }
}

fn byte_words(len: u64) -> Vec<(u64, Scalar)> {
    let width = byte_width(len);
    let size = width.size();
    let mut words: Vec<(u64, Scalar)> = (0..len / size).map(|i| (i * size, width)).collect();
    if len % size != 0 {
        words.push((len - size, width));
    }
    words
}

fn byte_word(c: &mut Code, p: AddressId, at: u64, width: Scalar, big_endian: bool) -> ValueId {
    let ty = Ty::Scalar(width);
    let address = c.const_byte_addr(AddressBase::Address(p), at, PlaceTy::Value(ty));
    let word = c.read_at(address, ty);
    if !big_endian || width == Scalar::U8 {
        return word;
    }
    let result = c.value(ty);
    c.inst(Inst::ScalarUnary {
        result,
        op: hirsel_core_ir::ScalarUnaryOp::SwapBytes,
        operand: word,
    });
    result
}

fn word_binary(
    c: &mut Code,
    width: Scalar,
    op: BinaryOp,
    left: ValueId,
    right: ValueId,
) -> ValueId {
    let result = c.value(Ty::Scalar(width));
    c.inst(Inst::Binary {
        result,
        op,
        left,
        right,
        fail: None,
    });
    result
}
