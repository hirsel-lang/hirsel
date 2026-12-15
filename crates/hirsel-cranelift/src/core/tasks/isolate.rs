use super::*;

impl Function<'_, '_, '_> {
    /// FAIL-16 isolate rows and a prepared step's reserve rows (PACK-14), which name the
    /// reserve word as their first argument. Returns the number of outputs written.
    pub(super) fn isolate_row(
        &mut self,
        op: RtOp,
        args: &[Value],
        fail: Option<BlockId>,
        outputs: &mut [Value],
    ) -> Result<usize> {
        let reserve = [self.context, args.first().copied().unwrap_or(self.context)];
        match op {
            RtOp::IsolateEnter { reserve: false } => {
                let values =
                    self.c_call(hirsel_core_isolate_enter, &[P], &[B, U], &[self.context])?;
                outputs[0] = values[0];
                outputs[1] = values[1];
                Ok(2)
            }
            RtOp::IsolateEnter { reserve: true } | RtOp::ReserveRefill => {
                let name = if op == RtOp::ReserveRefill {
                    hirsel_core_reserve_refill
                } else {
                    hirsel_core_reserve_enter
                };
                let values = self.c_call(name, &[P, U], &[B, U], &reserve)?;
                outputs[0] = values[0];
                outputs[1] = values[1];
                Ok(2)
            }
            RtOp::IsolateLeave { reserve: false } => {
                self.leave(hirsel_core_isolate_leave)?;
                Ok(0)
            }
            RtOp::IsolateLeave { reserve: true } | RtOp::ReserveDrop => {
                let name = if op == RtOp::ReserveDrop {
                    hirsel_core_reserve_drop
                } else {
                    hirsel_core_reserve_leave
                };
                self.c_call(name, &[P, U], &[], &reserve)?;
                Ok(0)
            }
            RtOp::IsolateCatch { reserve: true } => {
                let values = self.c_call(hirsel_core_reserve_catch, &[P, U], &[P, K], &reserve)?;
                self.call_failure(values[1], fail)?;
                outputs[0] = values[0];
                Ok(1)
            }
            RtOp::IsolateCatch { reserve: false } => {
                let values =
                    self.c_call(hirsel_core_isolate_catch, &[P], &[P, K], &[self.context])?;
                self.call_failure(values[1], fail)?;
                outputs[0] = values[0];
                Ok(1)
            }
            RtOp::ReserveNew => {
                outputs[0] = self.c_call(hirsel_core_reserve_new, &[P], &[U], &[self.context])?[0];
                Ok(1)
            }
            _ => unreachable!("isolate row selected by runtime_call"),
        }
    }
}
