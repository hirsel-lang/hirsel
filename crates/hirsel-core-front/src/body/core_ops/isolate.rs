use super::*;

impl Cx<'_, '_, '_> {
    /// FAIL-16 `isolate`, and std's prepared form (PACK-14) whose first argument is the
    /// reserve word: the body may not capture a mutable place.
    pub(super) fn pending_isolate(
        &mut self,
        f: usize,
        types: &[TyId],
        vals: &[Option<ValueId>],
        prepared: bool,
        result: TyId,
        n: NodeId,
    ) -> Option<ValueId> {
        let at = usize::from(prepared);
        let args = self.kids(n);
        let argument = args.get(at + 1).copied().unwrap_or(n);
        let body = vals.get(at).copied().flatten();
        let forbidden = body.is_some_and(|value| self.isolate_descriptor_forbidden(Some(value)))
            || args.get(at + 1).is_some_and(|arg| {
                self.p
                    .target(self.at, *arg)
                    .is_some_and(|target| match target {
                        Target::Binder(slot) => {
                            let var = self.var(*slot);
                            matches!(var.origin, Origin::ViewParam | Origin::MutParam)
                                && self.contains_callback_kind::<true>(var.ty)
                        }
                        _ => false,
                    })
            });
        if forbidden {
            self.refuse(
                "FAIL-16",
                argument,
                "isolate's body may not capture a mutable place",
            );
            return None;
        }
        let body_ty = self.p.fns[f]
            .params
            .get(at)
            .map(|p| subst(&mut self.t, p.ty, types))
            .unwrap_or(ERROR);
        let reserve = if prepared {
            Some(vals.first().copied().flatten()?)
        } else {
            None
        };
        self.lower_isolate(body_ty, body?, reserve, result, n)
    }

    /// std's private reserve rows (PACK-14): a refused refill is `Capacity` for one
    /// reserve, `charge::PREPARED_RESERVE`.
    pub(super) fn reserve_kernel(
        &mut self,
        kernel: Kernel,
        vals: &[Option<ValueId>],
        result: TyId,
        n: NodeId,
    ) -> Option<ValueId> {
        match kernel {
            Kernel::ReserveNew => self.runtime_row(RtOp::ReserveNew, &[], n).map(|v| v[0]),
            Kernel::ReserveRefill => {
                let [ok, available, ..] =
                    self.runtime_row(RtOp::ReserveRefill, &[Arg::Value(vals[0]?)], n)?;
                let requested = self.konst(
                    Ty::Scalar(Scalar::U64),
                    hirsel_core_layout::charge::PREPARED_RESERVE,
                    n,
                )?;
                self.runtime_result(
                    result,
                    ok,
                    n,
                    |_, _, _| {},
                    |cx, to, error| {
                        if let Some(at) =
                            cx.runtime_field(to, &[Step::CaseField { case: 1, field: 0 }], error, n)
                        {
                            cx.runtime_capacity(at, requested, available, n);
                        }
                    },
                )
            }
            Kernel::ReserveDrop => {
                self.runtime_row(RtOp::ReserveDrop, &[Arg::Value(vals[0]?)], n);
                None
            }
            _ => unreachable!("reserve kernel selected by runtime_kernel"),
        }
    }

    /// FAIL-16 `isolate`, or with `reserve` a prepared step's isolate (PACK-14) whose
    /// cell comes from that reserve: a spent reserve refuses with `Capacity`.
    pub(super) fn lower_isolate(
        &mut self,
        body_ty: TyId,
        body: ValueId,
        reserve: Option<ValueId>,
        result: TyId,
        n: NodeId,
    ) -> Option<ValueId> {
        let Some((_, inner, Some(capacity))) = self.result_parts(result) else {
            self.gap(n, "isolate result shape is not built");
            return None;
        };
        let Some((_, payload, Some(causes))) = self.result_parts(inner) else {
            self.gap(n, "isolate result shape is not built");
            return None;
        };
        let (Ok(Rep::Place(result_id)), Ok(Rep::Place(inner_id)), Ok(Rep::Place(capacity_id))) =
            (self.rep(result), self.rep(inner), self.rep(capacity))
        else {
            self.gap(n, "isolate result representation is not built");
            return None;
        };
        if !self.live() {
            return None;
        }

        let fresh = self
            .destination
            .filter(|&(node, to, _)| {
                node == n && self.b.addresses[to.index()].ty == PlaceTy::Declared(result_id)
            })
            .is_none_or(|(_, _, fresh)| fresh);
        let to = self.result_place(result, result_id, n);
        let word = reserve.map(Arg::Value);
        let word = word.as_slice();
        let prepared = reserve.is_some();
        let enter = RtOp::IsolateEnter { reserve: prepared };
        let [entered, room, ..] = match self.runtime_row(enter, word, n) {
            Some(values) => values,
            None => return None,
        };
        let body_block = self.new_block(&[]);
        let refused_block = self.new_block(&[]);
        let handler = self.new_block(&[]);
        let join = self.new_block(&[]);
        self.runtime_branch(entered, body_block, refused_block, n);

        self.start(body_block);
        self.inst(
            Inst::SetCase {
                address: to,
                case: 0,
            },
            n,
        );
        let inside = self.address(
            AddressBase::Address(to),
            &[Step::CaseField { case: 0, field: 0 }],
            PlaceTy::Declared(inner_id),
            n,
        );
        let rep = self.rep(payload).ok();
        let payload_at = match rep {
            Some(Rep::Place(id)) => {
                self.inst(
                    Inst::SetCase {
                        address: inside,
                        case: 0,
                    },
                    n,
                );
                Some(self.field_destination(
                    inside,
                    &[Step::CaseField { case: 0, field: 0 }],
                    id,
                    n,
                ))
            }
            _ => None,
        };
        let outer = std::mem::replace(&mut self.destination, payload_at.map(|at| (n, at, fresh)));
        let returned = self.call_lowered_fail(body_ty, body, n, handler);
        self.destination = outer;
        self.runtime_row(RtOp::IsolateLeave { reserve: prepared }, word, n);
        self.inst(
            Inst::SetCase {
                address: to,
                case: 0,
            },
            n,
        );
        self.inst(
            Inst::SetCase {
                address: inside,
                case: 0,
            },
            n,
        );
        if let Some(rep) = rep
            && let Some(value) = returned
            && let Some(place) = rep.stored()
        {
            let at = match payload_at {
                Some(at) => at,
                None => self.address(
                    AddressBase::Address(inside),
                    &[Step::CaseField { case: 0, field: 0 }],
                    place,
                    n,
                ),
            };
            self.install(at, rep, Some(value), n);
        }
        self.jump(join, &[], n);

        self.start(handler);
        let [caught, ..] = match self.runtime_row(RtOp::IsolateCatch { reserve: prepared }, word, n)
        {
            Some(values) => values,
            None => return None,
        };
        self.inst(
            Inst::SetCase {
                address: to,
                case: 0,
            },
            n,
        );
        let inside = self.address(
            AddressBase::Address(to),
            &[Step::CaseField { case: 0, field: 0 }],
            PlaceTy::Declared(inner_id),
            n,
        );
        self.inst(
            Inst::SetCase {
                address: inside,
                case: 1,
            },
            n,
        );
        if let Some(at) =
            self.runtime_field(inside, &[Step::CaseField { case: 1, field: 0 }], causes, n)
        {
            let caught_ty = self.b.values[caught.index()];
            self.runtime_store(at, &[Step::Field(0)], caught_ty, caught, n);
        }
        self.jump(join, &[], n);

        self.start(refused_block);
        self.inst(
            Inst::SetCase {
                address: to,
                case: 1,
            },
            n,
        );
        let capacity_at = self.address(
            AddressBase::Address(to),
            &[Step::CaseField { case: 1, field: 0 }],
            PlaceTy::Declared(capacity_id),
            n,
        );
        let charge = if prepared {
            hirsel_core_layout::charge::PREPARED_RESERVE
        } else {
            hirsel_core_layout::charge::CAUSE_CELL
        };
        let requested = match self.konst(Ty::Scalar(Scalar::U64), charge, n) {
            Some(value) => value,
            None => return None,
        };
        self.runtime_capacity(capacity_at, requested, room, n);
        self.jump(join, &[], n);

        self.start(join);
        let value = self.pointer(to, n);
        self.temp(result, Some(value));
        Some(value)
    }
}
