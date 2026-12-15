use super::*;

const BYTE_WORDS_MAX: u64 = 256;
/// Widest `Inline[u8, N]` whose fold is emitted as inline hash words. Wider
/// arrays fold through one `MapHashAddBytes` call, which produces the same stream.
const FOLD_WORDS_MAX: u64 = 64;

impl Derive<'_> {
    /// Folds `Inline[u8, N]` exactly as `map_hash::State::bytes` folds N bytes:
    /// the length word, each full little-endian word, then the zero-padded tail.
    pub(super) fn fold_array(
        &mut self,
        c: &mut Code,
        item: &FieldTy,
        p: AddressId,
        len: u64,
        state: ValueId,
    ) -> Result<(), &'static str> {
        if *item != FieldTy::Scalar(Scalar::U8) {
            return self.fold_sequence(c, item, p, false, Some(len), state);
        }
        if len > FOLD_WORDS_MAX {
            let data = c.pointer_of(self.module, p);
            let len = c.constant(len);
            self.runtime(c, RtOp::MapHashAddBytes, &[state, data, len]);
            return Ok(());
        }
        self.fold_byte_words(c, len, state, |c, at, width| {
            byte_word(c, p, at, width, false)
        });
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn fold_packed_array(
        &mut self,
        c: &mut Code,
        item: &FieldTy,
        blob: AddressId,
        at: ValueId,
        width: ValueId,
        len: u64,
        state: ValueId,
    ) -> Result<ValueId, &'static str> {
        let count = c.constant(len);
        if *item != FieldTy::Scalar(Scalar::U8) {
            return self.fold_packed_sequence(c, item, blob, at, width, count, state);
        }
        if len > FOLD_WORDS_MAX {
            let bytes = c.offset_value_ty(self.module, blob, at, count);
            self.runtime(c, RtOp::MapHashAddBytes, &[state, bytes, count]);
        } else {
            self.fold_byte_words(c, len, state, |c, off, width| {
                let off = c.constant(off);
                let off = c.binary(BinaryOp::Add, at, off);
                Self::packed_word(c, blob, off, width)
            });
        }
        Ok(c.binary(BinaryOp::Add, at, count))
    }

    fn fold_byte_words(
        &mut self,
        c: &mut Code,
        len: u64,
        state: ValueId,
        mut read: impl FnMut(&mut Code, u64, Scalar) -> ValueId,
    ) {
        let mut words = vec![c.constant(len)];
        for at in (0..len / 8).map(|i| i * 8) {
            words.push(read(c, at, Scalar::U64));
        }
        let tail = len % 8;
        if tail != 0 {
            // Every read stays inside the array: a short tail is built from two
            // overlapping reads, a long array reads its last full word and shifts.
            let start = len - tail;
            let word = if len >= 8 {
                let last = read(c, len - 8, Scalar::U64);
                shift(c, BinaryOp::Shr, last, 8 * (8 - tail))
            } else {
                let low = byte_width(tail);
                let size = low.size();
                let lo = read(c, start, low);
                let lo = c.widen(lo);
                if size == tail {
                    lo
                } else {
                    let hi = read(c, len - size, low);
                    let hi = c.widen(hi);
                    let hi = shift(c, BinaryOp::Shr, hi, 8 * (2 * size - tail));
                    let hi = shift(c, BinaryOp::Shl, hi, 8 * size);
                    c.binary(BinaryOp::BitOr, lo, hi)
                }
            };
            words.push(word);
        }
        for word in words {
            self.runtime(c, RtOp::MapHashAddWord, &[state, word]);
        }
    }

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

fn shift(c: &mut Code, op: BinaryOp, word: ValueId, bits: u64) -> ValueId {
    let bits = c.constant(bits);
    c.binary(op, word, bits)
}
