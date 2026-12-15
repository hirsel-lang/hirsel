use super::*;

impl Ctx<'_> {
    pub(super) fn raise(
        &self,
        cause: RaiseCause,
        cleanup: Option<BlockId>,
        bi: usize,
    ) -> Result<(), Error> {
        self.fail(cleanup, true).map_err(Error::Invalid)?;
        match &cause {
            RaiseCause::Fail(a) => {
                self.place(*a).map_err(Error::Invalid)?;
            }
            RaiseCause::Assert {
                text, left, right, ..
            } => {
                self.place(*text).map_err(Error::Invalid)?;
                let left = self.place(*left).map_err(Error::Invalid)?;
                let right = self.place(*right).map_err(Error::Invalid)?;
                let shown = match left {
                    PlaceTy::Declared(ty) => self.m.types.get(ty.index()).is_some(),
                    PlaceTy::Value(ty) => matches!(ty, Ty::Scalar(_)),
                };
                need(shown && left == right, || {
                    format!("b{bi}: assert operands need one scalar or declared type")
                })
                .map_err(Error::Invalid)?;
            }
            RaiseCause::Unwrap(Some(a)) => {
                let PlaceTy::Declared(ty) = self.place(*a).map_err(Error::Invalid)? else {
                    return Err(Error::Invalid(format!(
                        "b{bi}: unwrap needs a Result place"
                    )));
                };
                let result = self.m.types.get(ty.index()).is_some_and(|shape| {
                    matches!(shape.repr, hirsel_core_layout::Repr::Own | hirsel_core_layout::Repr::Scoped)
                        && matches!(&shape.body, hirsel_core_layout::Body::Variant(cases)
                            if cases.len() == 2 && cases[0].name == "Ok" && cases[1].name == "Error" && cases[1].fields.len() == 1)
                });
                need(result, || format!("b{bi}: unwrap needs a Result place"))
                    .map_err(Error::Invalid)?;
            }
            RaiseCause::Capacity {
                requested,
                available,
            } => {
                self.is(*requested, Ty::Scalar(Scalar::U64))
                    .map_err(Error::Invalid)?;
                self.is(*available, Ty::Scalar(Scalar::U64))
                    .map_err(Error::Invalid)?;
            }
            RaiseCause::Unwrap(None) | RaiseCause::Bounds => {}
        }
        Ok(())
    }
}

// A failed step catch still carries the failure. Its false edge can enter
// the reserve handler only when no ordinary edge can reach the catch itself.
pub(super) fn reserve_continuations(b: &Body, budget: &Debit<'_>) -> Result<(), Error> {
    let mut incoming = Vec::new();
    budget.reserve(&mut incoming, b.blocks.len())?;
    incoming.resize(b.blocks.len(), 0usize);
    for (bi, term) in b.terminators.iter().enumerate() {
        budget.check()?;
        if !matches!(term, Terminator::Raise { .. }) {
            crate::ir::terminator_successors(b, bi, |next| incoming[next.index()] += 1);
        }
    }
    let mut allowed = Vec::new();
    budget.reserve(&mut allowed, b.edges.len())?;
    allowed.resize(b.edges.len(), false);
    for (bi, term) in b.terminators.iter().enumerate().skip(1) {
        budget.check()?;
        if let Terminator::Branch { condition, no, .. } = *term
            && incoming[bi] == 0
            && b.blocks[bi].insts.len == 1
            && step_catch(b, bi) == Some(condition)
        {
            let target = b.edges[no.index()].target.index();
            if incoming[target] == 1
                && let Some(Inst::Call { call }) = b.blocks[target]
                    .insts
                    .get(&b.insts)
                    .and_then(|rows| rows.first())
                && b.calls[call.index()].callee
                    == Callee::Runtime(RtOp::IsolateCatch { reserve: true })
            {
                allowed[no.index()] = true;
            }
        }
    }
    for (i, e) in b.edges.iter().enumerate() {
        budget.check()?;
        need(!handler(b, e.target.index()) || allowed[i], || {
            format!("b{}: a handler entered by an edge", e.target.0)
        })
        .map_err(Error::Invalid)?;
    }
    Ok(())
}
