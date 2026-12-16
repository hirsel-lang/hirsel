use super::*;

impl Cx<'_, '_, '_> {
    pub(in crate::body) fn xxh3_short(
        &mut self,
        input: ValueId,
        inline_len: Option<ValueId>,
        n: NodeId,
    ) -> Option<ValueId> {
        let u64_ = Ty::Scalar(Scalar::U64);
        let (data, len) = match inline_len {
            Some(len) => (input, len),
            None => {
                let carrier = self.list_carrier(scalar(Scalar::U8), n)?;
                let byte_storage = self.e.byte_storage_ptr();
                (
                    self.read_sequence_word(input, 0, byte_storage, n),
                    self.carrier_word(input, carrier, SeqWord::Len, n),
                )
            }
        };
        let max = self.konst(u64_, 240, n)?;
        let valid = self.list_compare(CompareOp::Le, len, max, n);
        self.list_require_element(valid, n);
        Some(
            self.runtime_row(
                hirsel_core_ir::RtOp::Xxh3Short,
                &[Arg::Value(data), Arg::Value(len)],
                n,
            )?[0],
        )
    }

    pub(in crate::body) fn xxh3_stripes(
        &mut self,
        acc: ValueId,
        header: ValueId,
        secret: ValueId,
        offset: ValueId,
        n: NodeId,
    ) -> Option<ValueId> {
        let u64_ = Ty::Scalar(Scalar::U64);
        let carrier = self.list_carrier(scalar(Scalar::U8), n)?;
        let len = self.carrier_word(header, carrier, SeqWord::Len, n);
        let mask = self.konst(u64_, 63, n)?;
        let zero = self.konst(u64_, 0, n)?;
        let tail = self.value(u64_);
        self.inst(
            Inst::Binary {
                result: tail,
                op: BinaryOp::BitAnd,
                left: len,
                right: mask,
                fail: None,
            },
            n,
        );
        let whole = self.list_compare(CompareOp::Eq, tail, zero, n);
        self.list_require_element(whole, n);

        let key_end = self.konst(u64_, 128, n)?;
        let offset_in_range = self.list_compare(CompareOp::Le, offset, key_end, n);
        self.list_require_element(offset_in_range, n);
        let nonempty = self.list_compare(CompareOp::Ne, len, zero, n);
        let stripes = self.new_block(&[]);
        let done = self.new_block(&[]);
        self.list_branch(nonempty, stripes, done, n);
        self.start(stripes);

        let one = self.konst(u64_, 1, n)?;
        let six = self.konst(u64_, 6, n)?;
        let eight = self.konst(u64_, 8, n)?;
        let count = self.value(u64_);
        let fail = self.fail_to(n);
        self.inst(
            Inst::Binary {
                result: count,
                op: BinaryOp::Shr,
                left: len,
                right: six,
                fail,
            },
            n,
        );
        let (last, _) = self.list_arith(ArithOp::Sub, ArithMode::Wrapping, count, one, n);
        let (advance, _) = self.list_arith(ArithOp::Mul, ArithMode::Wrapping, last, eight, n);
        // Preserve the original debit before a bad final secret offset.
        // On success the paired kernel receives the already-offset secret.
        let (room, _) = self.list_arith(ArithOp::Sub, ArithMode::Wrapping, key_end, offset, n);
        let fits = self.list_compare(CompareOp::Le, advance, room, n);
        let valid = self.new_block(&[]);
        let invalid = self.new_block(&[]);
        self.list_branch(fits, valid, invalid, n);
        self.start(invalid);
        self.charge_work(table::XXH3, len, n)?;
        let cleanup = self.fail_to(n);
        self.end(
            Terminator::Raise {
                cause: hirsel_core_ir::RaiseCause::Bounds,
                cleanup,
            },
            Some(n),
        );
        self.start(valid);
        let byte_storage = self.e.byte_storage_ptr();
        let data = self.read_sequence_word(header, 0, byte_storage, n);
        self.xxh3_stripe_row(acc, data, secret, offset, Some(count), n)?;
        self.jump(done, &[], n);
        self.start(done);
        None
    }

    pub(in crate::body) fn xxh3_blocks(
        &mut self,
        acc: ValueId,
        header: ValueId,
        secret: ValueId,
        n: NodeId,
    ) -> Option<ValueId> {
        let u64_ = Ty::Scalar(Scalar::U64);
        let carrier = self.list_carrier(scalar(Scalar::U8), n)?;
        let len = self.carrier_word(header, carrier, SeqWord::Len, n);
        let mask = self.konst(u64_, 1023, n)?;
        let zero = self.konst(u64_, 0, n)?;
        let tail = self.value(u64_);
        self.inst(
            Inst::Binary {
                result: tail,
                op: BinaryOp::BitAnd,
                left: len,
                right: mask,
                fail: None,
            },
            n,
        );
        let whole = self.list_compare(CompareOp::Eq, tail, zero, n);
        self.list_require_element(whole, n);
        let nonempty = self.list_compare(CompareOp::Ne, len, zero, n);
        let blocks = self.new_block(&[]);
        let done = self.new_block(&[]);
        self.list_branch(nonempty, blocks, done, n);
        self.start(blocks);
        let ten = self.konst(u64_, 10, n)?;
        let count = self.value(u64_);
        let fail = self.fail_to(n);
        self.inst(
            Inst::Binary {
                result: count,
                op: BinaryOp::Shr,
                left: len,
                right: ten,
                fail,
            },
            n,
        );
        let byte_storage = self.e.byte_storage_ptr();
        let data = self.read_sequence_word(header, 0, byte_storage, n);
        let byte = PlaceTy::Value(Ty::Scalar(Scalar::U8));
        let key = self.address(AddressBase::Value(secret), &[Step::Index(zero)], byte, n);
        let key = self.pointer(key, n);
        let width = self.konst(u64_, 1024, n)?;
        let (bytes, _) = self.list_arith(ArithOp::Mul, ArithMode::Saturating, count, width, n);
        self.charge_work(table::XXH3, bytes, n)?;
        self.runtime_row(
            hirsel_core_ir::RtOp::Xxh3Blocks,
            &[
                Arg::Value(acc),
                Arg::Value(data),
                Arg::Value(key),
                Arg::Value(count),
            ],
            n,
        )?;
        self.jump(done, &[], n);
        self.start(done);
        None
    }

    pub(in crate::body) fn xxh3_stripe(
        &mut self,
        acc: ValueId,
        data: ValueId,
        secret: ValueId,
        offset: ValueId,
        n: NodeId,
    ) -> Option<ValueId> {
        let u64_ = Ty::Scalar(Scalar::U64);
        let key_end = self.konst(u64_, 128, n)?;
        let offset_in_range = self.list_compare(CompareOp::Le, offset, key_end, n);
        self.list_require_element(offset_in_range, n);
        self.xxh3_stripe_row(acc, data, secret, offset, None, n)?;
        None
    }

    fn xxh3_stripe_row(
        &mut self,
        acc: ValueId,
        data: ValueId,
        secret: ValueId,
        offset: ValueId,
        stripes: Option<ValueId>,
        n: NodeId,
    ) -> Option<()> {
        let byte = PlaceTy::Value(Ty::Scalar(Scalar::U8));
        let key = self.address(AddressBase::Value(secret), &[Step::Index(offset)], byte, n);
        let key = self.pointer(key, n);
        let count = if let Some(count) = stripes {
            let width = self.konst(Ty::Scalar(Scalar::U64), 64, n)?;
            let (bytes, _) = self.list_arith(ArithOp::Mul, ArithMode::Saturating, count, width, n);
            self.charge_work(table::XXH3, bytes, n)?;
            count
        } else {
            self.konst(Ty::Scalar(Scalar::U64), 1, n)?
        };
        self.runtime_row(
            hirsel_core_ir::RtOp::Xxh3Stripes,
            &[
                Arg::Value(acc),
                Arg::Value(data),
                Arg::Value(key),
                Arg::Value(count),
            ],
            n,
        )?;
        Some(())
    }
}
