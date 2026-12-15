//! The shared exit: returns that must end scoped slots and view invariants
//! branch here so the ends are emitted once.
use super::*;

pub(super) fn include_exit_liveness(exit_live: &mut Option<Vec<u64>>, live: &Option<Vec<u64>>) {
    match (exit_live, live) {
        (Some(all), Some(live)) => {
            all.resize(live.len(), 0);
            for (a, l) in all.iter_mut().zip(live) {
                *a |= l;
            }
        }
        (exit_live, _) => *exit_live = None,
    }
}

impl FunctionEmitter<'_> {
    /// Branches a return to the shared exit to end scoped slots and view
    /// invariants once.
    /// The raised exit and returns in the entry block or after a forwarded
    /// tail call stay put.
    pub(super) fn to_exit(&mut self, v: Option<(&Type, &Value)>) -> bool {
        let Some(from) = self.current else {
            return false;
        };
        if from == RAISED_EXIT
            || self.scoped_ended
            || (self.view_invariants.is_empty() && !self.scoped.slots.iter().any(|&s| s))
        {
            return false;
        }
        include_exit_liveness(&mut self.exit_live, &self.live);
        self.exits
            .push((v.map(|(t, v)| (t.clone(), v.clone())), from));
        self.flush_steps();
        self.br(Label::plain("exit"));
        true
    }
    /// Emits the shared exit, if any return branched to it. Ends the view
    /// invariants and scoped slots that may be live, then returns.
    pub(super) fn finish_exit(&mut self) {
        if self.exits.is_empty() {
            return;
        }
        let exits = std::mem::take(&mut self.exits);
        self.live = std::mem::replace(&mut self.exit_live, Some(Vec::new()));
        self.block(Label::plain("exit"));
        // The phi leads the block; the ends follow it.
        let value = exits[0].0.as_ref().map(|(t, _)| t.clone()).map(|t| {
            let incoming: Vec<(Value, Label)> = exits
                .into_iter()
                .map(|(v, from)| (v.unwrap().1, from))
                .collect();
            let v = self.emit(Operation::Phi(&t, &incoming));
            (t, v)
        });
        if !self.view_ends_before_exit {
            self.end_view_invariants();
        }
        self.end_scoped();
        if self.restore_context {
            context_reg::leave(self.sink, self.abi.target);
        }
        self.effect(Operation::Return(value.as_ref().map(|(t, v)| (t, v))));
    }
}
