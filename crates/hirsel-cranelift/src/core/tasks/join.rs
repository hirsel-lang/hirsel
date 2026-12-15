use super::*;

impl Function<'_, '_, '_> {
    /// `join` waits and may fail at `site`; `try_join` never waits or fails, and
    /// its kind `JOIN_RUNNING` leaves the handle with the caller.
    pub(super) fn task_join(
        &mut self,
        op: RtOp,
        args: &[Value],
        site: Value,
        fail: Option<BlockId>,
    ) -> Result<[Value; 2]> {
        if matches!(op, RtOp::Join { .. }) {
            let values = self.ctx_call(
                hirsel_core_join,
                &[P, P, P, U],
                &[K, P, K],
                &[args[0], args[1], site],
            )?;
            self.call_failure(values[2], fail)?;
            return Ok([values[0], values[1]]);
        }
        let values = self.ctx_call(
            hirsel_core_try_join,
            &[P, P, P],
            &[K, P],
            &[args[0], args[1]],
        )?;
        Ok([values[0], values[1]])
    }
}
