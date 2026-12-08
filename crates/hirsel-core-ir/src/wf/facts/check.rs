//! Fact verification for addresses, copies, and instructions (COREIR-POINTER-PROVENANCE §4.3).

use super::*;

impl<'a> Analysis<'a> {
    pub(super) fn verify_inst(&self, bi: usize, st: &State, inst: &Inst) -> Result<(), String> {
        match *inst {
            Inst::Address { address, .. } => self.verify_address(bi, st, address),
            Inst::Copy { to, from, len } | Inst::Move { to, from, len } => {
                self.verify_copy(bi, st, to, from, len)
            }
            _ => Ok(()),
        }
    }

    pub(super) fn verify_address(
        &self,
        bi: usize,
        st: &State,
        addr: AddressId,
    ) -> Result<(), String> {
        let info = &self.b.addresses[addr.index()];
        let steps = info.steps.get(&self.b.pools.steps).unwrap_or_default();
        if steps.is_empty() {
            return Ok(());
        }
        // Reconstruct prefix `At` and `Pl` as we walk `addr`'s own steps.
        let mut at = match info.base {
            AddressBase::Slot(s) => places::stated(self.m, self.b.slots[s.index()]),
            AddressBase::Address(x) => {
                if self.ats[x.index()].typed {
                    self.ats[x.index()].at.clone()
                } else {
                    At::Untyped
                }
            }
            AddressBase::Value(v) => match self.b.values[v.index()] {
                Ty::Ptr(pt) => pointee_at(self.m, pt),
                _ => At::Untyped,
            },
        };
        let mut pl = match info.base {
            AddressBase::Slot(s) => Pl {
                root: s.index(),
                steps: Vec::new(),
                cut: false,
            },
            AddressBase::Address(x) => self.addr_pl[x.index()].clone(),
            AddressBase::Value(v) => base_value_pl(self.b, self.ats, v, &self.addr_pl),
        };
        let counted_start = match info.base {
            AddressBase::Address(x) => self.ats[x.index()].counted.len(),
            _ => 0,
        };
        let mut deref_i = counted_start;

        for (si, s) in steps.iter().enumerate() {
            match *s {
                Step::CaseField { case, field: f } => {
                    let ok = st.mem.cases.get(&pl).is_some_and(|&(_, k)| k == case);
                    need(ok, || {
                        format!(
                            "b{bi}: a{}: case_field {case} where the case is not known",
                            addr.0
                        )
                    })?;
                    let At::Declared(t) = at else {
                        return Ok(());
                    };
                    let field = &self.m.types[t.index()].fields(Some(case)).unwrap()[f as usize];
                    at = places::field_at(self.m, &field.ty);
                    step(&mut pl, s);
                }
                Step::Index(idx) => {
                    let uw = places::unwrap(self.m, at.clone());
                    if let At::Array(e, len) = uw {
                        need(
                            st.val.proves_lt(self.term_of(idx), Term::Const(len)),
                            || {
                                format!(
                                    "b{bi}: a{}: index v{} not proven below inline array length {len}",
                                    addr.0, idx.0
                                )
                            },
                        )?;
                        at = places::field_at(self.m, &e);
                    } else {
                        // Storage (`At::Untyped` until slice 5).
                        at = At::Untyped;
                    }
                    step(&mut pl, s);
                }
                Step::Byte(off) => {
                    match &at {
                        At::Untyped => {
                            at = At::Untyped;
                        }
                        At::Static(d) => {
                            if let Some(Static::Bytes { bytes, .. }) = self.m.statics.get(d.index())
                                && si + 1 == steps.len()
                            {
                                let access =
                                    place_fixed_size(self.m, self.recipes, info.ty).unwrap_or(0);
                                let bound = bytes.len() as u64;
                                need(
                                    st.val.proves_range_in(
                                        self.term_of(off),
                                        Term::Const(access),
                                        Term::Const(bound),
                                    ),
                                    || {
                                        format!(
                                            "b{bi}: a{}: byte step v{} exceeds static d{} ({bound} bytes)",
                                            addr.0, off.0, d.0
                                        )
                                    },
                                )?;
                            }
                            at = places::stated(self.m, info.ty);
                        }
                        At::Descriptor(_) => {
                            at = places::stated(self.m, info.ty);
                        }
                        _ => {
                            let Some(access) = place_fixed_size(self.m, self.recipes, info.ty)
                            else {
                                return Err(format!(
                                    "b{bi}: a{}: byte step into non-fixed place",
                                    addr.0
                                ));
                            };
                            let uw = places::unwrap(self.m, at.clone());
                            if let At::Array(FieldTy::Scalar(Scalar::U8), len) = uw
                                && si + 1 == steps.len()
                            {
                                // Inline `u8` byte array (`Inline[u8, N]`): plain bytes only;
                                // admit a proven in-bounds range `[off, off + access) <= len`.
                                need(
                                    st.val.proves_range_in(
                                        self.term_of(off),
                                        Term::Const(access),
                                        Term::Const(len),
                                    ),
                                    || {
                                        format!(
                                            "b{bi}: a{}: byte step v{} not proven within inline byte array length {len}",
                                            addr.0, off.0
                                        )
                                    },
                                )?;
                            } else {
                                // Fixed-size place: offset MUST be constant, in bounds, and strictly plain.
                                let Some(k) =
                                    self.init_consts[off.index()].or_else(|| st.val.const_u64(off))
                                else {
                                    return Err(format!(
                                        "b{bi}: a{}: byte step v{} on fixed place is not a constant offset",
                                        addr.0, off.0
                                    ));
                                };
                                let end = k.checked_add(access).ok_or_else(|| {
                                    format!("b{bi}: a{}: byte offset overflow", addr.0)
                                })?;
                                need(plain_bytes_only(self.m, self.recipes, &at, k, end), || {
                                    format!(
                                        "b{bi}: a{}: byte step [{k}..{end}) touches non-plain or out-of-bounds bytes",
                                        addr.0
                                    )
                                })?;
                            }
                            at = places::stated(self.m, info.ty);
                        }
                    }
                    step(&mut pl, s);
                }
                Step::Deref => {
                    let node = self.ats[addr.index()]
                        .counted
                        .get(deref_i)
                        .copied()
                        .flatten()
                        .map_or(0, |t| t.0 + 1);
                    deref_i += 1;
                    at = deref_at(self.m, at);
                    enter(&mut pl, node);
                }
                Step::Field(f) => {
                    at = field_step_at(self.m, at, f);
                    step(&mut pl, s);
                }
                Step::Element(_) => {
                    if let At::Array(e, _) = at {
                        at = places::field_at(self.m, &e);
                    }
                    step(&mut pl, s);
                }
                Step::Seq(_) => {
                    at = places::stated(self.m, info.ty);
                    step(&mut pl, s);
                }
            }
        }
        Ok(())
    }

    pub(super) fn verify_copy(
        &self,
        bi: usize,
        st: &State,
        to: AddressId,
        from: AddressId,
        len: CopyLen,
    ) -> Result<(), String> {
        match len {
            CopyLen::Whole => Ok(()),
            CopyLen::Elements(n) => {
                for a in [to, from] {
                    if let Some((idx, arr_len)) = self.inline_array_index(a) {
                        let ok = st.val.const_u64(n) == Some(0)
                            || st.val.proves_range_in(
                                self.term_of(idx),
                                self.term_of(n),
                                Term::Const(arr_len),
                            );
                        need(ok, || {
                            format!(
                                "b{bi}: copy elements v{} on a{} exceeds inline array length {arr_len}",
                                n.0, a.0
                            )
                        })?;
                    }
                }
                Ok(())
            }
            CopyLen::Bytes(n) => {
                for a in [to, from] {
                    if !self.ats[a.index()].typed {
                        continue;
                    }
                    let (start, bound) = match self.fixed_byte_extent(st, a) {
                        Some(pair) => pair,
                        None => continue,
                    };
                    need(
                        st.val
                            .proves_range_in(start, self.term_of(n), Term::Const(bound)),
                        || format!("b{bi}: a{}: copy longer than its place", a.0),
                    )?;
                }
                Ok(())
            }
        }
    }

    pub(super) fn inline_array_index(&self, a: AddressId) -> Option<(ValueId, u64)> {
        if !self.ats[a.index()].typed {
            return None;
        }
        let info = &self.b.addresses[a.index()];
        let steps = info.steps.get(&self.b.pools.steps).unwrap_or_default();
        let (&Step::Index(idx), prefix) = steps.split_last()? else {
            return None;
        };
        let mut at = match info.base {
            AddressBase::Slot(s) => places::stated(self.m, self.b.slots[s.index()]),
            AddressBase::Address(x) => self.ats[x.index()].at.clone(),
            AddressBase::Value(v) => match self.b.values[v.index()] {
                Ty::Ptr(pt) => pointee_at(self.m, pt),
                _ => return None,
            },
        };
        for s in prefix {
            at = match *s {
                Step::Deref => deref_at(self.m, at),
                Step::Field(f) => field_step_at(self.m, at, f),
                Step::CaseField { case, field: f } => {
                    let At::Declared(t) = at else { return None };
                    let field = &self.m.types[t.index()].fields(Some(case))?[f as usize];
                    places::field_at(self.m, &field.ty)
                }
                Step::Element(_) => {
                    let At::Array(e, _) = at else { return None };
                    places::field_at(self.m, &e)
                }
                Step::Index(_) => {
                    let At::Array(e, _) = places::unwrap(self.m, at) else {
                        return None;
                    };
                    places::field_at(self.m, &e)
                }
                _ => return None,
            };
        }
        match places::unwrap(self.m, at) {
            At::Array(_, len) => Some((idx, len)),
            _ => None,
        }
    }

    pub(super) fn fixed_byte_extent(&self, st: &State, a: AddressId) -> Option<(Term, u64)> {
        let info = &self.b.addresses[a.index()];
        let steps = info.steps.get(&self.b.pools.steps).unwrap_or_default();
        if let Some(&Step::Byte(off)) = steps.last() {
            let mut at = match info.base {
                AddressBase::Slot(s) => places::stated(self.m, self.b.slots[s.index()]),
                AddressBase::Address(x) => self.ats[x.index()].at.clone(),
                AddressBase::Value(v) => match self.b.values[v.index()] {
                    Ty::Ptr(pt) => pointee_at(self.m, pt),
                    _ => return None,
                },
            };
            for s in &steps[..steps.len() - 1] {
                at = match *s {
                    Step::Deref => deref_at(self.m, at),
                    Step::Field(f) => field_step_at(self.m, at, f),
                    Step::CaseField { case, field: f } => {
                        let At::Declared(t) = at else { return None };
                        let field = &self.m.types[t.index()].fields(Some(case))?[f as usize];
                        places::field_at(self.m, &field.ty)
                    }
                    _ => return None,
                };
            }
            match at {
                At::Static(d) => match self.m.statics.get(d.index()) {
                    Some(Static::Bytes { bytes, .. }) => {
                        return Some((self.term_of(off), bytes.len() as u64));
                    }
                    _ => return None,
                },
                At::Descriptor(_) | At::Untyped => return None,
                _ => {
                    let sz = at_fixed_size(self.m, self.recipes, &at)?;
                    let start = st.val.const_u64(off).map_or(self.term_of(off), Term::Const);
                    return Some((start, sz));
                }
            }
        }
        match &self.ats[a.index()].at {
            At::Static(d) => match self.m.statics.get(d.index()) {
                Some(Static::Bytes { bytes, .. }) => Some((Term::Const(0), bytes.len() as u64)),
                _ => None,
            },
            At::Descriptor(_) | At::Untyped => None,
            at => {
                let sz = at_fixed_size(self.m, self.recipes, at)?;
                Some((Term::Const(0), sz))
            }
        }
    }
}
