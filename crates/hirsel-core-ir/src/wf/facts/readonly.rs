//! Static carrier storage is read-only (G-96): a carrier made from a static's
//! bytes, a descriptor's identity or a relocated static `String` points at R/NX
//! data, and no body writes through it. `MemFacts::static_carriers` is a may-fact
//! (union at joins); a carrier leaves it only by being overwritten whole or by a
//! `grow` whose result is proven non-null.
//!
//! Hirsel gap: a callee writing through a `mut` parameter that holds a static
//! carrier is not seen here; each body is checked alone.

use super::*;

/// The storage of carrier `c` may be the storage of static carrier `t` or lie
/// inside it: `c` is `t` or reached through `t`'s storage, or `c` is cut and may
/// stand for `t`.
fn may_reach(t: &Pl, c: &Pl) -> bool {
    if t.root != c.root {
        return false;
    }
    let agree = t.steps.iter().zip(&c.steps).all(|(&x, &y)| {
        let ((k, s, e), (l, u, f)) = (x, y);
        x == y || (matches!((k, l), (3 | 4, 3 | 4)) && s < f && u < e)
    });
    agree && (c.steps.len() >= t.steps.len() || c.cut)
}

/// `inner` is `outer` or lies inside it on a definite path.
fn within(outer: &Pl, inner: &Pl) -> bool {
    !outer.cut && outer.root == inner.root && inner.steps.starts_with(&outer.steps)
}

impl<'a> Analysis<'a> {
    fn tainted(&self, st: &State, pl: &Pl) -> bool {
        st.mem.static_carriers.keys().any(|t| within(t, pl))
    }

    /// Track which carriers may hold static storage across `inst`.
    pub(super) fn step_static(&self, st: &mut State, inst: &Inst) {
        match *inst {
            Inst::Carrier { to, kind } => {
                let c = self.addr_pl[to.index()].clone();
                let from_static = match kind {
                    CarrierKind::Static { .. }
                    | CarrierKind::StaticComputed { .. }
                    | CarrierKind::DescriptorIdentity { .. }
                    | CarrierKind::DescriptorRevision { .. } => true,
                    CarrierKind::Block { block, .. } => {
                        self.static_string_res.contains_key(&block.0)
                    }
                    CarrierKind::Slice { from, .. }
                    | CarrierKind::Column { from, .. }
                    | CarrierKind::MapGroups { from }
                    | CarrierKind::FrozenView { from } => {
                        self.tainted(st, &self.addr_pl[from.index()])
                    }
                    _ => false,
                };
                st.mem.static_carriers.retain(|k, _| !within(&c, k));
                if from_static {
                    st.mem.static_carriers.insert(c, None);
                }
            }
            Inst::Copy { to, from, len } | Inst::Move { to, from, len } => {
                let to_pl = &self.addr_pl[to.index()];
                let from_pl = &self.addr_pl[from.index()];
                let mut made: Vec<Pl> = Vec::new();
                for t in st.mem.static_carriers.keys() {
                    if within(from_pl, t) {
                        let mut moved = to_pl.clone();
                        moved
                            .steps
                            .extend_from_slice(&t.steps[from_pl.steps.len()..]);
                        moved.cut |= t.cut;
                        made.push(moved);
                    } else if within(t, from_pl) {
                        made.push(to_pl.clone());
                    }
                }
                if matches!(len, CopyLen::Whole) {
                    st.mem.static_carriers.retain(|k, _| !within(to_pl, k));
                }
                for g in made {
                    st.mem.static_carriers.insert(g, None);
                }
            }
            Inst::Grow {
                result, carrier, ..
            } => {
                let c = &self.addr_pl[carrier.index()];
                if let Some(o) = st.mem.static_carriers.get_mut(c) {
                    *o = Some(result.0);
                }
            }
            _ => {}
        }
    }

    /// A static carrier's capacity word is 0 (eval `carrier static`,
    /// `rt.static_string`), so an access proven within the capacity word, not
    /// the length, cannot be one into static storage.
    fn within_capacity(&self, st: &State, acc: &StorageAccess, range: Option<Term>) -> bool {
        let (carrier, start, len) = match *acc {
            StorageAccess::Index { ref carrier, idx } => {
                (carrier, idx, range.unwrap_or(Term::Const(1)))
            }
            StorageAccess::Byte {
                ref carrier,
                off,
                width,
            } => match (range, width) {
                (Some(r), _) => (carrier, off, r),
                (None, Some(w)) => (carrier, off, Term::Const(w)),
                (None, None) => return false,
            },
            StorageAccess::MapHeader { .. } | StorageAccess::DirectMapGroups => return false,
        };
        let start = self.term_of(start);
        let caps = st
            .mem
            .carrier_words
            .get(&(carrier.clone(), CarrierWord::Cap));
        caps.into_iter()
            .flatten()
            .any(|&cap| st.val.proves_range_in(start, len, cap))
    }

    /// Refuse a write landing in, or reaching through, static carrier storage
    /// unless it is proven within the carrier's capacity.
    pub(super) fn verify_static_writes(
        &self,
        bi: usize,
        st: &State,
        inst: &Inst,
    ) -> Result<(), String> {
        if st.mem.static_carriers.is_empty() {
            return Ok(());
        }
        // Each written address, with the element or byte count of a ranged write.
        let mut written: Vec<(AddressId, Option<Term>)> = Vec::new();
        match *inst {
            Inst::Copy { to: a, len, .. } | Inst::Move { to: a, len, .. } => {
                let range = match len {
                    CopyLen::Whole => None,
                    CopyLen::Elements(n) | CopyLen::Bytes(n) => Some(self.term_of(n)),
                };
                written.push((a, range));
            }
            Inst::PutLanes { to: a, count, .. } => written.push((a, Some(self.term_of(count)))),
            Inst::Store { address: a, .. }
            | Inst::SetCase { address: a, .. }
            | Inst::Closure { to: a, .. }
            | Inst::Drop { address: a, .. }
            | Inst::Grow { carrier: a, .. }
            | Inst::Carrier { to: a, .. }
            | Inst::PromoteFrame { carrier: a } => written.push((a, None)),
            Inst::Call { call } => {
                let site = &self.b.calls[call.index()];
                let args = site.args.get(&self.b.pools.args).unwrap_or_default();
                if site.callee == Callee::Runtime(RtOp::ZeroBytes) {
                    if let Some(&Arg::Value(base)) = args.get(1)
                        && let Some(a) = self.ptr_source[base.index()]
                    {
                        written.push((a, None));
                    }
                }
                let sig = &self.m.signatures[site.signature.index()];
                let skip = usize::from(matches!(site.callee, Callee::Closure(_)));
                let params = sig
                    .dest
                    .map(|ty| Param::Address {
                        place: PlaceTy::Declared(ty),
                        loan: Loan::Mut,
                    })
                    .into_iter()
                    .chain(sig.params.iter().skip(skip).copied());
                for (arg, p) in args.iter().zip(params) {
                    if let (
                        Arg::Address(a),
                        Param::Address {
                            loan: Loan::Mut | Loan::Take,
                            ..
                        },
                    ) = (*arg, p)
                    {
                        written.push((a, None));
                    }
                }
            }
            _ => {}
        }
        for (a, range) in written {
            let acc = &self.addr_storage[a.index()];
            let ranged = acc.trailing.iter().map(|s| (s, range));
            let mut all = acc.prefix.iter().map(|s| (s, None)).chain(ranged);
            let hit = all.any(|(s, range)| {
                let carrier = match s {
                    StorageAccess::Index { carrier, .. }
                    | StorageAccess::MapHeader { carrier, .. }
                    | StorageAccess::Byte { carrier, .. } => carrier,
                    StorageAccess::DirectMapGroups => return false,
                };
                st.mem.static_carriers.keys().any(|t| may_reach(t, carrier))
                    && !self.within_capacity(st, s, range)
            });
            need(!hit, || {
                format!("b{bi}: a{}: writes static carrier storage", a.0)
            })?;
        }
        Ok(())
    }
}
