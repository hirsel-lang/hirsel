use super::*;

impl Cx<'_, '_, '_> {
    pub(super) fn stop(&mut self, vals: &[Option<ValueId>], n: NodeId) -> Option<ValueId> {
        if self.live() {
            let head = self.runtime_take_handle(vals[0]?, n);
            self.consume(vals[0], n);
            self.runtime_row(RtOp::FailCauses, &[Arg::Value(head)], n)?;
            self.end(Terminator::Unreachable, Some(n));
        }
        None
    }
}
