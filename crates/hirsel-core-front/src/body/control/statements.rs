use super::*;

impl Cx<'_, '_, '_> {
    pub(super) fn statements(&mut self, n: NodeId, want: Option<Want>) -> (TyId, Option<ValueId>) {
        let stmts = self.kids(n);
        let mut diverged = false;
        // A statement that failed to parse may have been the block's value (PROG-8).
        let lost = stmts.iter().any(|&s| self.kind(s) == NodeKind::Error);
        for (i, &s) in stmts.iter().enumerate() {
            crate::cost_scope!("construct", format!("{:?}", self.kind(s)));
            crate::cost_scope!(
                "construct-state",
                format!(
                    "{:?}/{}",
                    self.kind(s),
                    if self.broken { "gap" } else { "live" }
                )
            );
            self.out.counts.nodes += 1;
            if let Some(statement) = self.anchor(s) {
                self.b.debug.statements.push(statement);
            }
            let last = i + 1 == stmts.len();
            let freezes = self.freezes.len();
            let owners = self.owner_mark();
            match self.kind(s) {
                // The tail's temporaries last to the end of the enclosing statement.
                NodeKind::ExpressionStatement if last => {
                    let r = self.result_expr(self.kids(s)[0], want);
                    self.tail_ty = self.synth_ty;
                    return r;
                }
                NodeKind::ExpressionStatement | NodeKind::Discard => {
                    let (t, _) = self.expr(self.kids(s)[0], None);
                    if self.result_parts(t).is_some_and(|(_, _, e)| e.is_some()) {
                        self.refuse(
                            "LANG-18",
                            self.kids(s)[0],
                            "an unused Result is discarded explicitly with `let _`",
                        );
                        return (ERROR, None);
                    }
                    diverged |= t == NEVER;
                }
                NodeKind::Let | NodeKind::LetMut => diverged |= self.let_(s),
                NodeKind::Assign => diverged |= self.assign(s),
                NodeKind::Error => self.halt(),
                _ => unreachable!("the parser produces only the handled statement kinds"),
            }
            if self.out.resource_refusal.is_some() {
                return (ERROR, None);
            }
            // A temporary view ends with its statement (OWN-8), and so does every
            // temporary nothing took (LANG-6).
            self.unfreeze(freezes, |h| (h != Hold::View(Extent::Temp)).then_some(h));
            self.end_owners(owners, None, true, s);
        }
        let t = if diverged {
            NEVER
        } else if lost {
            ERROR
        } else {
            UNIT
        };
        match want {
            Some(w) if t != NEVER => {
                self.coerce(t, w, n);
                (if w.payload == 0 { w.ty } else { t }, None)
            }
            _ => (t, None),
        }
    }

    /// `q = e` and `q op= e` (OWN-12): `q` is writable (OWN-5), not frozen, and reserved
    /// while `e` is evaluated.
    fn assign(&mut self, s: NodeId) -> bool {
        if self.patterns.guard {
            self.refuse("LANG-17", s, "a match guard cannot assign");
            return false;
        }
        let c = self.kids(s);
        let (place, value) = (c[0], c[1]);
        let op = self.token_text(s);
        self.out.counts.uses += 1;
        let at = match self.place(place) {
            Ok(Some(at)) => at,
            Ok(None) => {
                let mut target = place;
                while matches!(
                    self.kind(target),
                    NodeKind::Group | NodeKind::Projection | NodeKind::Index
                ) {
                    target = self.kids(target)[0];
                }
                // A place naming what the resolver could not find is poisoned (PROG-8).
                if self.kind(target) == NodeKind::Path
                    && matches!(self.p.target(self.at, target), Some(Target::Missing))
                {
                    self.halt();
                    return false;
                }
                if self.kind(target) == NodeKind::Ascription {
                    let refusals = self.out.refusals.len();
                    self.expr(target, None);
                    if self.out.refusals.len() != refusals {
                        return false;
                    }
                }
                // Classify an index's base even when it is a temporary, so the
                // LANG-21 operand rule also owns invalid index assignments.
                else if self.kind(place) == NodeKind::Index {
                    let base = self.kids(place)[0];
                    let (mut ty, _) = self.expr(base, None);
                    while let Some(payload) = self.holder_payload(ty) {
                        ty = payload;
                    }
                    let (collection, _) = self.indexed_type(ty);
                    if self.index_element(collection, place).is_err() {
                        return false;
                    }
                }
                self.refuse("OWN-12", place, "assignment requires a writable place");
                return false;
            }
            Err(()) => return false,
        };
        let q = at.place.slot;
        if !self.step_write(q, place) || !self.capture_assignment(q, place) {
            return false;
        }
        let var = self.var(q);
        // OWN-12: a writable place, or a `let` declared without a value while uninit.
        let fresh = var.origin == Origin::Let && var.avail == Avail::Uninit && at.place.len == 0;
        if !(var.origin.writable() || fresh) || at.shared {
            let name = self.slot_name(q);
            self.refuse(
                "OWN-12",
                place,
                format!("this place of `{name}` is not writable"),
            );
            return false;
        }
        // OWN-5: a part of a slot is assigned only while the slot is live.
        if at.place.len > 0 && var.avail != Avail::Live {
            self.need_live(q, place);
            return false;
        }
        self.check_holds(at.place, Act::Write, place);
        let compound = op != "=";
        if compound {
            self.need_live(q, place);
        }
        let reserved = self.freezes.len();
        self.freeze(at.place, Hold::Assign, place);
        let (address, emitted) = match var.binding {
            Binding::Slot(a) if at.place.len == 0 => (a, true),
            _ => match self.field_address(at, place) {
                Some((a, _)) => (Some(a), true),
                None => (None, false),
            },
        };
        if !emitted && self.live() && self.ir_ty(at.ty).is_some() {
            unreachable!("a checked writable place with a built representation has an address");
        }
        let diverged = if !compound {
            let (t, v) = self.expr(value, expect(at.ty));
            let address = self.assigned_address(at, place, address);
            if self.descriptor_store(at, v, value, place) {
                self.anchor_store(at, value, v, s);
                self.capture_store(at, t, place);
            }
            if let (Some(address), Ok(r)) = (address, self.rep(at.ty)) {
                // OWN-12: the old value is cleaned when it is live, or maybe with its
                // flag set; then the new one is installed and the flag set (T3.2-T3.4).
                // A part is assigned only while its slot is live (OWN-5), so the old
                // part is live and cleaned alone.
                // A `mut` parameter owns no row here but is always live. An old value
                // whose cleanup runs code is finalized after the install (T3.2).
                let saved = self.save_old(q, at.place.len == 0, address, at.ty, s);
                if saved.is_none() {
                    if at.place.len == 0 && self.var(q).own.is_some() {
                        self.drop_old(q, s);
                    } else if var.avail == Avail::Live {
                        self.drop_at(address, at.ty, s);
                    }
                }
                // A view place lends the new value's bytes; their owner keeps them.
                self.install_typed(address, at.ty, r, v, s);
                if at.place.len == 0 {
                    self.installed(q, s);
                }
                if let Some(Some(saved)) = saved {
                    self.finalize_old(saved, s);
                }
            }
            t == NEVER
        } else {
            // Compound: resolve once, read the old value, evaluate the right side,
            // compute, install; plain-only, and every type built here is plain.
            self.out.counts.places += 1;
            let bop = op.trim_end_matches('=');
            let old = address
                .filter(|_| self.live())
                .and_then(|a| self.load_at_address(a, at.ty, s));
            let before = self.out.refusals.len();
            let rv = self.second_operand(s, value, at.ty);
            let t = if self.out.refusals.len() > before {
                ERROR
            } else {
                at.ty
            };
            let address = self.assigned_address(at, place, address);
            if let Some(new) = self.arith(bop, at.ty, old, rv, s)
                && let (Some(address), Ok(rep)) = (address, self.rep(at.ty))
            {
                self.install(address, rep, Some(new), s);
            }
            t == NEVER
        };
        // The install ends the reservation; the record is the one pushed above, and
        // `e`'s own temporaries after it stay to the statement's end.
        self.unfreeze_at(reserved);
        if at.place.len == 0 {
            self.set(q, Avail::Live, s);
        }
        diverged
    }

    /// The address of assigned place `at` once its right side is evaluated. That side
    /// may call out or write, which ends what the place's index checks proved, so an
    /// indexed place is derived again, checks included. OWN-12 reserves the place
    /// meanwhile, so the checks pass as they did.
    fn assigned_address(
        &mut self,
        at: At,
        place: NodeId,
        address: Option<AddressId>,
    ) -> Option<AddressId> {
        let steps = at.place.start as usize..(at.place.start + at.place.len) as usize;
        let indexed = self.steps[steps]
            .iter()
            .any(|k| matches!(k, PStep::Index { .. }));
        if indexed && address.is_some() && self.live() {
            return self.field_address(at, place).map(|(a, _)| a);
        }
        address
    }
}
