use super::*;

impl Cx<'_, '_, '_> {
    pub(super) fn runtime_network(
        &mut self,
        op: HostOp,
        f: usize,
        vals: &[Option<ValueId>],
        result: TyId,
        n: NodeId,
    ) -> Option<ValueId> {
        if matches!(
            op,
            HostOp::HandoverClaim
                | HostOp::HandoverExchange
                | HostOp::HandoverMeta
                | HostOp::HandoverInspect
                | HostOp::HandoverAdopt
        ) {
            return self.runtime_handover(op, f, vals, result, n);
        }
        self.runtime_net(op, f, vals, result, n)
    }

    fn runtime_handover(
        &mut self,
        op: HostOp,
        f: usize,
        vals: &[Option<ValueId>],
        result: TyId,
        n: NodeId,
    ) -> Option<ValueId> {
        let mut args = Vec::new();
        for (i, v) in vals.iter().enumerate() {
            let v = (*v)?;
            match (op, i) {
                (HostOp::HandoverExchange, 4) | (HostOp::HandoverClaim, 2 | 3) => {
                    let ty = self.p.fns[f].params[i].ty;
                    args.extend(self.net_until(ty, v, n)?.map(Arg::Value));
                }
                (HostOp::HandoverInspect, 0) => args.push(Arg::Value(self.runtime_key(v, n))),
                _ => args.push(Arg::Value(v)),
            }
        }
        let [word, ..] = self.runtime_row(RtOp::Host(op), &args, n)?;
        if op != HostOp::HandoverAdopt {
            return Some(word);
        }
        let id = self.runtime_type(result, n)?;
        let to = self.new_slot(PlaceTy::Declared(id), n);
        self.runtime_store(to, &[], Ty::Scalar(Scalar::U64), word, n);
        let value = self.pointer(to, n);
        self.temp(result, Some(value));
        Some(value)
    }
}
