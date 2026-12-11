use super::*;
use hirsel_core_ir::{ArithMode, ArithOp};

impl Cx<'_, '_, '_> {
    pub(super) fn write_tail(
        &mut self,
        tail: ValueId,
        total: ValueId,
        pieces: Vec<Piece>,
        n: NodeId,
    ) -> Value {
        let fits = self.format_call(
            FormatFunction::BytebufTailFits,
            &[],
            &[Some(tail), Some(total)],
            n,
        )?;
        let writing = self.new_block(&[]);
        let done = self.new_block(&[]);
        self.list_branch(fits, writing, done, n);
        self.start(writing);
        for piece in pieces {
            let site = piece.node;
            let source = piece.arguments[0];
            let helper = match piece.render {
                Render::Text | Render::Bool => FormatFunction::BytebufTailText,
                Render::RawBytes => FormatFunction::BytebufTailAppend,
                Render::Integer { .. } => FormatFunction::StringIntegerTail,
                Render::HexBytes => {
                    self.write_hex_chunks(piece, |cx, data, _| {
                        cx.format_call(
                            FormatFunction::BytebufTailAppend,
                            &[],
                            &[Some(tail), Some(data)],
                            site,
                        )?;
                        Some(())
                    })?;
                    continue;
                }
                _ => {
                    self.write_tail_field(tail, piece)?;
                    continue;
                }
            };
            self.format_call(helper, &[], &[Some(tail), source], site)?;
        }
        self.jump(done, &[], n);
        self.start(done);
        Some(fits)
    }

    fn write_tail_field(&mut self, tail: ValueId, mut piece: Piece) -> Option<()> {
        let n = piece.node;
        let count = piece.size?;
        let zero = self.format_word(0, n)?;
        let test = self.new_block(&[Ty::Scalar(Scalar::U64)]);
        let store = self.new_block(&[]);
        let done = self.new_block(&[]);
        self.jump(test, &[zero], n);
        self.start(test);
        let index = self.b.blocks[test.index()]
            .params
            .get(&self.b.pools.values)?[0];
        let more = self.list_compare(CompareOp::Lt, index, count, n);
        self.list_branch(more, store, done, n);
        self.start(store);
        piece.arguments.push(Some(index));
        let value = self.format_call(piece.writer, &[], &piece.arguments, n)?;
        self.format_call(
            FormatFunction::BytebufTailByte,
            &[],
            &[Some(tail), Some(value)],
            n,
        )?;
        let one = self.format_word(1, n)?;
        let next = self
            .list_arith(ArithOp::Add, ArithMode::Wrapping, index, one, n)
            .0;
        self.jump(test, &[next], n);
        self.start(done);
        Some(())
    }
}
