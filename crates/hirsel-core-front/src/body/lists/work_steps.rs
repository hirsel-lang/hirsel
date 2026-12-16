use super::*;
use hirsel_core_ids::work_steps::Work;
use hirsel_core_ir::RtOp;

impl Cx<'_, '_, '_> {
    pub(in crate::body) fn source_step(&mut self, n: NodeId) {
        if self.steps_in_source && self.live() {
            let fail = self.fail_to(n);
            self.inst(Inst::Step { fail }, n);
        }
    }
    pub(in crate::body) fn complete_iteration(&mut self, n: NodeId) {
        self.source_step(n);
        if self.steps_in_source {
            self.inst(Inst::LoopIteration, n);
        }
    }
    pub(in crate::body) fn charge_work(
        &mut self,
        work: Work,
        units: ValueId,
        n: NodeId,
    ) -> Option<()> {
        let u64_ = Ty::Scalar(Scalar::U64);
        let shift = self.konst(u64_, u64::from(work.shift), n)?;
        let weight = self.konst(u64_, work.weight, n)?;
        self.runtime_row(
            RtOp::WorkSteps,
            &[Arg::Value(units), Arg::Value(shift), Arg::Value(weight)],
            n,
        )?;
        Some(())
    }

    pub(in crate::body) fn charge_elements(
        &mut self,
        work: Work,
        item: TyId,
        count: ValueId,
        n: NodeId,
    ) -> Option<()> {
        let size = self.layout_size(item, true, n)?;
        let (units, _) = self.list_arith(ArithOp::Mul, ArithMode::Saturating, count, size, n);
        self.charge_work(work, units, n)
    }

    pub(in crate::body) fn open_span(
        &mut self,
        helper: &str,
        units: ValueId,
        n: NodeId,
    ) -> Option<ValueId> {
        let open = self.p.core_function("int", helper)?;
        let (_, sig) = self.instance_row(open, &[], n).ok()?;
        let Param::Address { place, .. } = self.e.module.signatures[sig.index()].params[0] else {
            return None;
        };
        let row = self.new_slot(place, n);
        let word = Ty::Scalar(Scalar::U64);
        let zero = self.konst(word, 0, n)?;
        for i in 0..hirsel_core_ir::paired_work::CURSOR_WORDS {
            let at = self.konst(word, i, n)?;
            let address = self.address(
                AddressBase::Address(row),
                &[Step::Field(0), Step::Element(at)],
                PlaceTy::Value(word),
                n,
            );
            self.inst(
                Inst::Store {
                    address,
                    value: zero,
                },
                n,
            );
        }
        let pointer = self.pointer(row, n);
        self.emit_call(open, &[], &[Some(pointer), Some(units)], UNIT, n);
        Some(pointer)
    }

    pub(in crate::body) fn span_end(&mut self, row: ValueId, n: NodeId) -> Option<ValueId> {
        let word = Ty::Scalar(Scalar::U64);
        let zero = self.konst(word, 0, n)?;
        let end = self.address(
            AddressBase::Value(row),
            &[Step::Field(0), Step::Element(zero)],
            PlaceTy::Value(word),
            n,
        );
        Some(self.read_bits(end, word, n))
    }

    pub(in crate::body) fn settle_span(
        &mut self,
        row: ValueId,
        done: ValueId,
        finish: bool,
        n: NodeId,
    ) -> Option<()> {
        let progress = self.p.core_function("int", "work_progress")?;
        let finish = self.konst(Ty::Scalar(Scalar::U64), u64::from(finish), n)?;
        self.emit_call(
            progress,
            &[],
            &[Some(row), Some(done), Some(finish)],
            UNIT,
            n,
        );
        Some(())
    }

    // Keep an invariant item private until its last logical unit is offered.
    pub(in crate::body) fn span_cover(
        &mut self,
        row: ValueId,
        position: ValueId,
        n: NodeId,
    ) -> Option<()> {
        let test = self.new_block(&[]);
        let settle = self.new_block(&[]);
        let ready = self.new_block(&[]);
        self.jump(test, &[], n);
        self.start(test);
        let end = self.span_end(row, n)?;
        let fits = self.list_compare(CompareOp::Le, position, end, n);
        self.list_branch(fits, ready, settle, n);
        self.start(settle);
        self.settle_span(row, end, false, n)?;
        self.jump(test, &[], n);
        self.start(ready);
        Some(())
    }
}
