use super::*;

impl Cx<'_, '_, '_> {
    pub(super) fn runtime_intake(
        &mut self,
        op: HostOp,
        f: usize,
        vals: &[Option<ValueId>],
        result: TyId,
        n: NodeId,
    ) -> Option<ValueId> {
        if !op.admits_intake_site(&self.fd.path)
            || self.p.fns[f].visibility != hirsel_core_resolve::Visibility::Module
        {
            self.refuse(
                "SECRET-2",
                n,
                "a private credential operation requires its checked call site",
            );
            return None;
        }
        let last = vals.len() - 1;
        let mut operands = vec![vals[0]?];
        for (i, &v) in vals.iter().enumerate().take(last).skip(1) {
            let v = v?;
            operands.push(if self.p.byte_secret(self.p.fns[f].params[i].ty) {
                self.runtime_key(v, n)
            } else {
                v
            });
        }
        operands.extend(self.net_until(self.p.fns[f].params[last].ty, vals[last]?, n)?);
        let args: Vec<_> = operands.into_iter().map(Arg::Value).collect();
        let [value, tag, _, _] = self.runtime_outputs::<4>(RtOp::Host(op), &args, n)?;
        let byte = Ty::Scalar(Scalar::U8);
        let ok = self.runtime_compare(byte, tag, 0, n)?;
        self.runtime_result(
            result,
            ok,
            n,
            |cx, to, ty| {
                if ty != UNIT
                    && let Some(at) =
                        cx.runtime_field(to, &[Step::CaseField { case: 0, field: 0 }], ty, n)
                {
                    cx.runtime_store(at, &[], Ty::Scalar(Scalar::U64), value, n);
                }
            },
            |cx, to, ty| {
                let Some(at) =
                    cx.runtime_field(to, &[Step::CaseField { case: 1, field: 0 }], ty, n)
                else {
                    return;
                };
                let join = cx.new_block(&[]);
                for case in 0..3 {
                    let Some(is_case) = cx.runtime_compare(byte, tag, u64::from(case + 1), n)
                    else {
                        return;
                    };
                    let yes = cx.new_block(&[]);
                    let no = cx.new_block(&[]);
                    cx.runtime_branch(is_case, yes, no, n);
                    cx.start(yes);
                    cx.inst(Inst::SetCase { address: at, case }, n);
                    cx.jump(join, &[], n);
                    cx.start(no);
                }
                cx.inst(
                    Inst::SetCase {
                        address: at,
                        case: 3,
                    },
                    n,
                );
                cx.jump(join, &[], n);
                cx.start(join);
            },
        )
    }
    pub(super) fn runtime_cred_fetch(
        &mut self,
        f: usize,
        vals: &[Option<ValueId>],
        result: TyId,
        n: NodeId,
    ) -> Option<ValueId> {
        let u = Ty::Scalar(Scalar::U64);
        let byte = Ty::Scalar(Scalar::U8);
        let mut operands = vec![vals[0]?, vals[1]?, vals[2]?];
        operands.extend(self.net_until(self.p.fns[f].params[3].ty, vals[3]?, n)?);
        let args: Vec<_> = operands.into_iter().map(Arg::Value).collect();
        let [value, error, code, written] =
            self.runtime_outputs::<4>(RtOp::Host(HostOp::CredFetch), &args, n)?;
        let invalid = self.konst(byte, 6, n)?;
        let decided = self.test(CompareOp::Le, error, invalid, n);
        self.raise_unless(decided, value, written, n);
        let ok = self.runtime_compare(byte, error, 0, n)?;
        self.runtime_result(
            result,
            ok,
            n,
            |cx, to, ty| {
                if let Some(pair) =
                    cx.runtime_field(to, &[Step::CaseField { case: 0, field: 0 }], ty, n)
                {
                    if let Some((_, secret)) = cx.net_field(ty, pair, 0, n) {
                        cx.runtime_store(secret, &[], u, value, n);
                    }
                    cx.runtime_store(pair, &[Step::Field(1)], u, written, n);
                }
            },
            |cx, to, ty| {
                if let Some(at) =
                    cx.runtime_field(to, &[Step::CaseField { case: 1, field: 0 }], ty, n)
                {
                    cx.runtime_cred_error(at, ty, [error, code, value, written], n);
                }
            },
        )
    }

    fn runtime_cred_error(
        &mut self,
        to: AddressId,
        ty: TyId,
        [error, code, value, written]: [ValueId; 4],
        n: NodeId,
    ) {
        let u = Ty::Scalar(Scalar::U64);
        let byte = Ty::Scalar(Scalar::U8);
        let join = self.new_block(&[]);
        for case in 0..5 {
            let Some(on) = self.runtime_compare(byte, error, u64::from(case + 1), n) else {
                return;
            };
            let yes = self.new_block(&[]);
            let no = self.new_block(&[]);
            self.runtime_branch(on, yes, no, n);
            self.start(yes);
            self.inst(Inst::SetCase { address: to, case }, n);
            match case {
                0 => {
                    let room = |field| Step::CaseField { case: 0, field };
                    self.runtime_store(to, &[room(0)], u, value, n);
                    self.runtime_store(to, &[room(1)], u, written, n);
                }
                1 | 2 => {
                    let tag = self.value(byte);
                    self.inst(
                        Inst::Convert {
                            result: tag,
                            flag: None,
                            operand: written,
                            mode: ConvertMode::Truncate,
                        },
                        n,
                    );
                    if let Some((inner, at)) = self.net_case_field(ty, to, case, 0, n) {
                        if case == 1 {
                            self.runtime_net_error(at, inner, tag, code, n);
                        } else {
                            self.runtime_io_error(at, tag, code, n);
                        }
                    }
                }
                4 => {}
                _ => {
                    let status = self.value(Ty::Scalar(Scalar::U16));
                    self.inst(
                        Inst::Convert {
                            result: status,
                            flag: None,
                            operand: value,
                            mode: ConvertMode::Truncate,
                        },
                        n,
                    );
                    self.runtime_store(
                        to,
                        &[Step::CaseField { case: 3, field: 0 }],
                        Ty::Scalar(Scalar::U16),
                        status,
                        n,
                    );
                }
            }
            self.jump(join, &[], n);
            self.start(no);
        }
        self.inst(
            Inst::SetCase {
                address: to,
                case: 5,
            },
            n,
        );
        self.jump(join, &[], n);
        self.start(join);
    }
}
