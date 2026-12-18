use super::*;

impl<'c, 'a> Cx<'c, 'a, '_> {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn runtime_spawn(
        &mut self,
        x: TyId,
        r: TyId,
        tasks: ValueId,
        bytes: ValueId,
        value: Option<ValueId>,
        function: ValueId,
        result: TyId,
        try_spawn: bool,
        n: NodeId,
    ) -> Option<ValueId> {
        let logical = self.layout_size(r, true, n)?;
        let xrep = self.rep_at(x, n)?;
        let rid = self.runtime_type(r, n)?;
        let (xid, input, function, value) = self.task_entry_adapter(x, r, function, value, n)?;
        let u = Ty::Scalar(Scalar::U64);
        let one = self.konst(u, 1, n)?;
        let overhead = self.konst(
            u,
            hirsel_core_layout::charge::TASK_RECORD + hirsel_core_layout::charge::CAUSE_CELL,
            n,
        )?;
        let base = self.runtime_charge(logical, one, overhead, n)?;
        let requested = self.runtime_charge(bytes, one, base, n)?;
        let [task, available, ..] = self.runtime_row(
            RtOp::Spawn { x: xid, r: rid },
            &[
                Arg::Value(bytes),
                Arg::Address(input),
                Arg::Value(function),
                Arg::Value(tasks),
            ],
            n,
        )?;
        let task_ty = self.b.values[task.index()];
        let ok = self.runtime_nonzero(task_ty, task, n)?;
        if !try_spawn {
            return self.runtime_admitted(result, ok, [requested, available], n, |cx, to| {
                cx.consume(value, n);
                cx.runtime_store(to, &[Step::Field(0)], task_ty, task, n);
            });
        }
        self.consume(value, n);
        self.runtime_result(
            result,
            ok,
            n,
            |cx, to, ty| {
                if let Some(at) =
                    cx.runtime_field(to, &[Step::CaseField { case: 0, field: 0 }], ty, n)
                {
                    cx.runtime_store(at, &[Step::Field(0)], task_ty, task, n);
                }
            },
            |cx, to, pair| {
                let TyKind::Tuple(types) = cx.t.kind(pair).clone() else {
                    return;
                };
                if let Some(to) =
                    cx.runtime_field(to, &[Step::CaseField { case: 1, field: 0 }], pair, n)
                {
                    if let Some(capacity) = cx.runtime_field(to, &[Step::Field(0)], types[0], n) {
                        cx.runtime_capacity(capacity, requested, available, n);
                    }
                    if let Some(at) = cx.runtime_field(to, &[Step::Field(1)], x, n) {
                        cx.install(at, xrep, value, n);
                    }
                }
            },
        )
    }
}
