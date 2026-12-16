use super::*;

const WORD: Ty = Ty::Scalar(Scalar::U64);
const WORDS: u64 = hirsel_core_ir::paired_work::CURSOR_WORDS;

#[derive(Clone, Copy)]
pub(super) struct Cursor {
    row: TypeId,
    address: AddressId,
    slot: SlotId,
}

impl Cursor {
    // A resumed continuation is reached from dispatch, so the address
    // computed on the initial entry no longer dominates.
    pub(super) fn local(self, c: &mut Code) -> Self {
        let address = c.addr_at(
            AddressBase::Slot(self.slot),
            &[],
            PlaceTy::Declared(self.row),
        );
        Self { address, ..self }
    }

    pub(super) fn end(self, c: &mut Code) -> ValueId {
        let zero = c.constant(0);
        let end = c.sub_addr(
            self.address,
            &[Step::Field(0), Step::Element(zero)],
            PlaceTy::Value(WORD),
        );
        c.read_at(end, WORD)
    }

    pub(super) fn close(self, c: &mut Code) {
        c.inst(Inst::StorageDead { slot: self.slot });
    }
}

impl Derive<'_> {
    // The evaluator charges the entire row here. Native code substitutes the
    // metered operation only on a trusted generated glue instance.
    pub(in crate::body) fn cursor_body(
        &mut self,
        c: &mut Code,
        ty: TypeId,
        op: KeyOp,
        [row, units]: [ValueId; 2],
    ) -> Result<(), &'static str> {
        let Some([field]) = self.module.types[ty.index()].fields(None) else {
            return Err("invalid clone cursor");
        };
        if field.ty != FieldTy::Array(Box::new(FieldTy::Scalar(Scalar::U64)), WORDS) {
            return Err("invalid clone cursor shape");
        }
        let work = match op {
            KeyOp::Progress | KeyOp::TransferCopy => return Ok(()),
            KeyOp::OpenCopy => table::COPY,
            KeyOp::OpenItems => table::CLONE_ITEM,
            _ => unreachable!("only clone cursor operations use this body"),
        };
        let shift = c.constant(u64::from(work.shift));
        let weight = c.constant(work.weight);
        self.runtime(c, hirsel_core_ir::RtOp::WorkSteps, &[units, shift, weight]);
        let zero = c.constant(0);
        let end = c.addr_at(
            AddressBase::Value(row),
            &[Step::Field(0), Step::Element(zero)],
            PlaceTy::Value(WORD),
        );
        c.store_at(end, units);
        Ok(())
    }

    pub(super) fn cursor_call(
        &mut self,
        c: &mut Code,
        op: KeyOp,
        row: Cursor,
        units: ValueId,
        fail: BlockId,
    ) -> Result<(), &'static str> {
        let f = self.function(row.row, op)?;
        let saved = c.unwind.replace(fail);
        self.emit_call(c, f, &[Arg::Address(row.address), Arg::Value(units)]);
        c.unwind = saved;
        Ok(())
    }

    pub(super) fn open_cursor(
        &mut self,
        c: &mut Code,
        op: KeyOp,
        units: ValueId,
        fail: BlockId,
    ) -> Result<Cursor, &'static str> {
        let field = FieldTy::Array(Box::new(FieldTy::Scalar(Scalar::U64)), WORDS);
        let row = seq_wrapper_row(self.module, &mut self.recipes, &field)?;
        let slot = SlotId(c.body.slots.len() as u32);
        c.body.slots.push(PlaceTy::Declared(row));
        c.inst(Inst::StorageLive { slot });
        let address = c.addr_at(AddressBase::Slot(slot), &[], PlaceTy::Declared(row));
        let zero = c.constant(0);
        for i in 0..WORDS {
            let at = c.constant(i);
            let word = c.sub_addr(
                address,
                &[Step::Field(0), Step::Element(at)],
                PlaceTy::Value(WORD),
            );
            c.store_at(word, zero);
        }
        let cursor = Cursor { row, address, slot };
        self.cursor_call(c, op, cursor, units, fail)?;
        Ok(cursor)
    }

    pub(super) fn progress(
        &mut self,
        c: &mut Code,
        row: Cursor,
        done: ValueId,
        fail: BlockId,
    ) -> Result<(), &'static str> {
        self.cursor_call(c, KeyOp::Progress, row, done, fail)
    }

    // Only the private carrier owns this allocation until the last offer.
    // On a refused progress call its one allocation must be released.
    pub(super) fn copy_bytes(
        &mut self,
        c: &mut Code,
        row: Cursor,
        from: AddressId,
        to: AddressId,
        len: ValueId,
        fail: BlockId,
    ) -> Result<(), &'static str> {
        let zero = c.constant(0);
        let head = c.block(&[WORD]);
        let body = c.block(&[]);
        let done = c.block(&[]);
        c.jump(head, &[zero]);
        c.start(head);
        let i = c.params(head)[0];
        let more = c.compare(CompareOp::Lt, i, len);
        c.branch(more, body, done);
        c.start(body);
        let bad = c.block(&[]);
        for carrier in [from, to] {
            let current = c.read_seq_word(carrier, SeqWord::Len, WORD);
            let fits = c.compare(CompareOp::Lt, i, current);
            let next = c.block(&[]);
            c.branch(fits, next, bad);
            c.start(next);
        }
        let place = PlaceTy::Value(Ty::Scalar(Scalar::U8));
        let src = c.sub_addr(from, &[Step::Deref, Step::Byte(i)], place);
        let dst = c.sub_addr(to, &[Step::Deref, Step::Byte(i)], place);
        let byte = c.read_at(src, Ty::Scalar(Scalar::U8));
        c.store_at(dst, byte);
        let one = c.constant(1);
        let next = c.binary(BinaryOp::Add, i, one);
        let end = row.end(c);
        let at_end = c.compare(CompareOp::Eq, next, end);
        let settle = c.block(&[]);
        let resume = c.block(&[]);
        c.branch(at_end, settle, resume);
        c.start(settle);
        self.progress(c, row, next, fail)?;
        c.jump(resume, &[]);
        c.start(resume);
        c.jump(head, &[next]);
        c.start(bad);
        c.end(Terminator::Unreachable);
        c.start(done);
        row.close(c);
        Ok(())
    }
}

impl Derive<'_> {
    // Column layout is physical. The charge is logical, in row order,
    // with one residual across every field, including the final row.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn copy_rows(
        &mut self,
        c: &mut Code,
        cursor: Cursor,
        carriers: [AddressId; 2],
        item: &FieldTy,
        columns: bool,
        len: ValueId,
        fail: BlockId,
    ) -> Result<(), &'static str> {
        let fields = if columns {
            hirsel_core_layout::columns(&self.module.types, item)
                .into_iter()
                .cloned()
                .collect::<Vec<_>>()
        } else {
            vec![item.clone()]
        };
        let row_width = hirsel_core_layout::field_size(&self.module.types, &self.recipes, item).2;
        let width = c.constant(row_width);
        let zero = c.constant(0);
        let head = c.block(&[WORD]);
        let body = c.block(&[]);
        let done = c.block(&[]);
        let trap = c.block(&[]);
        c.jump(head, &[zero]);
        c.start(head);
        let i = c.params(head)[0];
        let more = c.compare(CompareOp::Lt, i, len);
        c.branch(more, body, done);
        c.start(body);
        let base = c.mul(i, width);
        let mut offset = 0;
        for (k, field) in fields.iter().enumerate() {
            let field_width =
                hirsel_core_layout::field_size(&self.module.types, &self.recipes, field).2;
            if field_width == 0 {
                continue;
            }
            let bytes = c.constant(offset);
            let start = c.binary(BinaryOp::Add, base, bytes);
            let split = !table::COPY.quantum().is_multiple_of(field_width)
                || !row_width.is_multiple_of(field_width)
                || !offset.is_multiple_of(field_width);
            if split {
                self.cursor_call(c, KeyOp::TransferCopy, cursor, start, fail)?;
            } else {
                // Settle an exact boundary before forming either indexed place.
                let end = cursor.end(c);
                let full = c.compare(CompareOp::Eq, start, end);
                let settle = c.block(&[]);
                let ready = c.block(&[]);
                c.branch(full, settle, ready);
                c.start(settle);
                self.progress(c, cursor, start, fail)?;
                c.jump(ready, &[]);
                c.start(ready);
            }
            offset += field_width;
            for carrier in carriers {
                let current = c.read_seq_word(carrier, SeqWord::Len, WORD);
                let fits = c.compare(CompareOp::Lt, i, current);
                let ok = c.block(&[]);
                c.branch(fits, ok, trap);
                c.start(ok);
            }
            let place = field_place_ty(self.module, &mut self.recipes, field)?;
            let path: &[_] = if columns {
                &[Step::Deref, Step::Field(k as u32), Step::Index(i)]
            } else {
                &[Step::Deref, Step::Index(i)]
            };
            let [from, to] = carriers.map(|a| c.sub_addr(a, path, place));
            c.inst(Inst::Copy {
                to,
                from,
                len: CopyLen::Whole,
                transfer: if columns {
                    Transfer::Plain
                } else {
                    Transfer::Lend
                },
            });
        }
        let one = c.constant(1);
        let next = c.binary(BinaryOp::Add, i, one);
        c.jump(head, &[next]);
        c.start(trap);
        c.end(Terminator::Unreachable);
        c.start(done);
        let total = c.mul(len, width);
        self.progress(c, cursor, total, fail)?;
        cursor.close(c);
        Ok(())
    }
}

// A worklist entry holds four words. Save two opaque six-word cursors in
// three typed entries immediately below the ordinary continuation. Nothing
// fallible runs between these pushes. Both resume and unwind pop all three.
const SPILL: u64 = 4;
const PARTS: u64 = 2 * WORDS / SPILL;
const _: () = assert!(PARTS * SPILL == 2 * WORDS);

fn word_at(c: &mut Code, address: AddressId, i: u64) -> AddressId {
    let index = c.constant(i);
    c.sub_addr(
        address,
        &[Step::Field(0), Step::Element(index)],
        PlaceTy::Value(WORD),
    )
}

impl Derive<'_> {
    fn spill_slot(&mut self, c: &mut Code) -> Result<(TypeId, SlotId, AddressId), &'static str> {
        let field = FieldTy::Array(Box::new(FieldTy::Scalar(Scalar::U64)), SPILL);
        let frame = seq_wrapper_row(self.module, &mut self.recipes, &field)?;
        let slot = SlotId(c.body.slots.len() as u32);
        c.body.slots.push(PlaceTy::Declared(frame));
        c.inst(Inst::StorageLive { slot });
        let at = c.addr_at(AddressBase::Slot(slot), &[], PlaceTy::Declared(frame));
        Ok((frame, slot, at))
    }

    pub(super) fn push_cursors(
        &mut self,
        c: &mut Code,
        rows: [Cursor; 2],
    ) -> Result<(), &'static str> {
        let (frame, slot, at) = self.spill_slot(c)?;
        for part in 0..PARTS {
            for j in 0..SPILL {
                let i = part * SPILL + j;
                let src = word_at(c, rows[(i / WORDS) as usize].address, i % WORDS);
                let dst = word_at(c, at, j);
                let bits = c.read_at(src, WORD);
                c.store_at(dst, bits);
            }
            self.runtime_args(
                c,
                hirsel_core_ir::RtOp::GluePush { frame },
                &[Arg::Address(at)],
            );
        }
        c.inst(Inst::StorageDead { slot });
        for row in rows {
            row.close(c);
        }
        Ok(())
    }

    pub(super) fn pop_cursors(
        &mut self,
        c: &mut Code,
        mark: ValueId,
        rows: Option<[Cursor; 2]>,
    ) -> Result<(), &'static str> {
        let rows = rows.map(|pair| {
            pair.map(|row| {
                c.inst(Inst::StorageLive { slot: row.slot });
                row.local(c)
            })
        });
        let (frame, slot, at) = self.spill_slot(c)?;
        let trap = c.block(&[]);
        for part in (0..PARTS).rev() {
            let present = self
                .runtime_args(
                    c,
                    hirsel_core_ir::RtOp::GluePop { frame },
                    &[Arg::Value(mark), Arg::Address(at)],
                )
                .unwrap();
            let resume = c.block(&[]);
            c.branch(present, resume, trap);
            c.start(resume);
            if let Some(rows) = rows {
                for j in 0..SPILL {
                    let i = part * SPILL + j;
                    let src = word_at(c, at, j);
                    let dst = word_at(c, rows[(i / WORDS) as usize].address, i % WORDS);
                    let bits = c.read_at(src, WORD);
                    c.store_at(dst, bits);
                }
            }
        }
        c.inst(Inst::StorageDead { slot });
        let done = detour(c);
        c.start(trap);
        c.end(Terminator::Unreachable);
        c.start(done);
        Ok(())
    }
}
