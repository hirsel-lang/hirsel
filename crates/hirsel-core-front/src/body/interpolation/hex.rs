use super::*;
use hirsel_core_ir::{ArithMode, ArithOp};

const HEX_CHUNK: u64 = 512;

impl Cx<'_, '_, '_> {
    pub(super) fn write_hex_chunks(
        &mut self,
        piece: Piece,
        mut append: impl FnMut(&mut Self, ValueId, ValueId) -> Option<()>,
    ) -> Option<()> {
        let n = piece.node;
        let source = piece.arguments[0]?;
        let carrier = self.list_carrier(scalar(Scalar::U8), n)?;
        let len = self.carrier_word(source, carrier, SeqWord::Len, n);
        let zero = self.format_word(0, n)?;
        let chunk = self.format_word(HEX_CHUNK, n)?;
        let test = self.new_block(&[Ty::Scalar(Scalar::U64)]);
        let encode = self.new_block(&[]);
        let done = self.new_block(&[]);
        self.jump(test, &[zero], n);
        self.start(test);
        let at = self.b.blocks[test.index()]
            .params
            .get(&self.b.pools.values)?[0];
        let more = self.list_compare(CompareOp::Lt, at, len, n);
        self.list_branch(more, encode, done, n);
        self.start(encode);
        let left = self
            .list_arith(ArithOp::Sub, ArithMode::Wrapping, len, at, n)
            .0;
        let within = self.list_compare(CompareOp::Lt, left, chunk, n);
        let short = self.new_block(&[]);
        let full = self.new_block(&[]);
        let render = self.new_block(&[Ty::Scalar(Scalar::U64)]);
        self.list_branch(within, short, full, n);
        self.start(short);
        self.jump(render, &[left], n);
        self.start(full);
        self.jump(render, &[chunk], n);
        self.start(render);
        let count = self.b.blocks[render.index()]
            .params
            .get(&self.b.pools.values)?[0];
        let encoded =
            self.format_call(piece.writer, &[], &[Some(source), Some(at), Some(count)], n)?;
        let size = self
            .list_arith(ArithOp::Add, ArithMode::Wrapping, count, count, n)
            .0;
        let bytes = self.byte_literal_ty()?;
        let data = self.inline_byte_slice(2 * HEX_CHUNK, Some(encoded), zero, size, bytes, n)?;
        let offset = self
            .list_arith(ArithOp::Add, ArithMode::Wrapping, at, at, n)
            .0;
        append(self, data, offset)?;
        let next = self
            .list_arith(ArithOp::Add, ArithMode::Wrapping, at, count, n)
            .0;
        self.jump(test, &[next], n);
        self.start(done);
        Some(())
    }
}
