//! Per-body analysis metadata, branch refinement, memory kills, and transfer functions.

use super::*;

/// Precomputed body metadata for the facts pass.
pub(super) struct Analysis<'a> {
    pub(super) m: &'a Module,
    pub(super) b: &'a Body,
    pub(super) ats: &'a [Walked],
    pub(super) recipes: &'a [RecipeRow],
    /// Definite place `Pl` for each address (from `roots::resolve`).
    pub(super) addr_pl: Vec<Pl>,
    /// Slot privacy: `true` when slot `s`'s address never leaves the body (§4.2).
    pub(super) slot_private: Vec<bool>,
    /// Entry values that are address parameters (`Param::Address` or `dest`).
    pub(super) addr_param_roots: BTreeSet<usize>,
    /// Constant `u64` / integer values from `Inst::Const` (for fast step checks).
    pub(super) init_consts: Vec<Option<u64>>,
    /// Null pointer constants (`Const { bits: 0 }` of `Ty::Ptr`).
    pub(super) null_consts: Vec<bool>,
    pub(super) bool_exprs: Vec<Option<BoolExpr>>,
    pub(super) adds: Vec<AddDef>,
    pub(super) subs: Vec<SubDef>,
    /// For each type `t`, whether `t` is a variant and its case count.
    pub(super) variant_cases: Vec<Option<u32>>,
}

impl<'a> Analysis<'a> {
    pub(super) fn new(
        m: &'a Module,
        sig: &Signature,
        b: &'a Body,
        ats: &'a [Walked],
        roots: &Roots,
        recipes: &'a [RecipeRow],
        scratch: &Debit<'_>,
    ) -> Result<Self, Error> {
        let mut init_consts = Vec::new();
        scratch.reserve(&mut init_consts, b.values.len())?;
        init_consts.resize(b.values.len(), None);
        let mut null_consts = Vec::new();
        scratch.reserve(&mut null_consts, b.values.len())?;
        null_consts.resize(b.values.len(), false);
        let mut bool_exprs = Vec::new();
        scratch.reserve(&mut bool_exprs, b.values.len())?;
        bool_exprs.resize(b.values.len(), None);
        let mut adds = Vec::new();
        let mut subs = Vec::new();

        for inst in &b.insts {
            scratch.check()?;
            match *inst {
                Inst::Const { result, bits } => {
                    let ty = b.values[result.index()];
                    if ty.int().is_some() {
                        init_consts[result.index()] = Some(bits);
                    } else if matches!(ty, Ty::Ptr(_)) && bits == 0 {
                        null_consts[result.index()] = true;
                    }
                }
                Inst::Compare {
                    result,
                    op,
                    left,
                    right,
                } => {
                    bool_exprs[result.index()] = Some(BoolExpr::Cmp { op, left, right });
                }
                Inst::Unary {
                    result,
                    op: UnaryOp::Not,
                    operand,
                    ..
                } => {
                    bool_exprs[result.index()] = Some(BoolExpr::Not(operand));
                }
                Inst::Binary {
                    result,
                    op: BinaryOp::BitAnd,
                    left,
                    right,
                    ..
                } if b.values[result.index()] == Ty::Scalar(Scalar::Bool) => {
                    bool_exprs[result.index()] = Some(BoolExpr::And(left, right));
                }
                Inst::Binary {
                    result,
                    op: BinaryOp::BitOr,
                    left,
                    right,
                    ..
                } if b.values[result.index()] == Ty::Scalar(Scalar::Bool) => {
                    bool_exprs[result.index()] = Some(BoolExpr::Or(left, right));
                }
                Inst::Binary {
                    result,
                    op: BinaryOp::Add,
                    left,
                    right,
                    ..
                } if b.values[result.index()] == Ty::Scalar(Scalar::U64) => {
                    scratch.reserve(&mut adds, 1)?;
                    adds.push(AddDef {
                        result: result.0,
                        left: Term::Val(left.0),
                        right: Term::Val(right.0),
                        always_no_wrap: true,
                    });
                }
                Inst::Binary {
                    result,
                    op: BinaryOp::Sub,
                    left,
                    right,
                    ..
                } if b.values[result.index()] == Ty::Scalar(Scalar::U64) => {
                    scratch.reserve(&mut subs, 1)?;
                    subs.push(SubDef {
                        result: result.0,
                        left: Term::Val(left.0),
                        right: Term::Val(right.0),
                    });
                }
                Inst::IntArith {
                    result,
                    flag,
                    op: ArithOp::Add,
                    mode: ArithMode::Wrapping | ArithMode::Checked,
                    left,
                    right,
                } if b.values[result.index()] == Ty::Scalar(Scalar::U64) => {
                    scratch.reserve(&mut adds, 1)?;
                    adds.push(AddDef {
                        result: result.0,
                        left: Term::Val(left.0),
                        right: Term::Val(right.0),
                        always_no_wrap: false,
                    });
                    if let Some(f) = flag {
                        bool_exprs[f.index()] = Some(BoolExpr::CheckedOverflow {
                            op: ArithOp::Add,
                            left,
                            right,
                            result,
                        });
                    }
                }
                Inst::IntArith {
                    result,
                    flag,
                    op: ArithOp::Sub,
                    mode: ArithMode::Wrapping | ArithMode::Checked,
                    left,
                    right,
                } if b.values[result.index()] == Ty::Scalar(Scalar::U64) => {
                    scratch.reserve(&mut subs, 1)?;
                    subs.push(SubDef {
                        result: result.0,
                        left: Term::Val(left.0),
                        right: Term::Val(right.0),
                    });
                    if let Some(f) = flag {
                        bool_exprs[f.index()] = Some(BoolExpr::CheckedOverflow {
                            op: ArithOp::Sub,
                            left,
                            right,
                            result,
                        });
                    }
                }
                _ => {}
            }
        }

        // Canonicalize constant operands inside AddDef / SubDef.
        for a in &mut adds {
            if let Term::Val(v) = a.left
                && let Some(k) = init_consts[v as usize]
            {
                a.left = Term::Const(k);
            }
            if let Term::Val(v) = a.right
                && let Some(k) = init_consts[v as usize]
            {
                a.right = Term::Const(k);
            }
        }
        for s in &mut subs {
            if let Term::Val(v) = s.left
                && let Some(k) = init_consts[v as usize]
            {
                s.left = Term::Const(k);
            }
            if let Term::Val(v) = s.right
                && let Some(k) = init_consts[v as usize]
            {
                s.right = Term::Const(k);
            }
        }

        // Compute `Pl` for each address from `roots::resolve`.
        let mut addr_pl = Vec::new();
        scratch.reserve(&mut addr_pl, b.addresses.len())?;
        for i in 0..b.addresses.len() {
            scratch.check()?;
            let a = AddressId(i as u32);
            let pl = build_pl(b, ats, roots, a);
            addr_pl.push(pl);
        }

        // Compute entry address-parameter roots (including `dest`).
        let mut addr_param_roots = BTreeSet::new();
        let entry_vals = b
            .blocks
            .first()
            .and_then(|k| k.params.get(&b.pools.values))
            .unwrap_or_default();
        let mut ei = 0;
        if sig.dest.is_some() {
            if let Some(&v) = entry_vals.get(ei) {
                addr_param_roots.insert(b.slots.len() + v.index());
            }
            ei += 1;
        }
        for p in &sig.params {
            if matches!(p, Param::Address { .. })
                && let Some(&v) = entry_vals.get(ei)
            {
                addr_param_roots.insert(b.slots.len() + v.index());
            }
            ei += 1;
        }

        // Compute private slots (§4.2): a slot is private when its address never leaves the body
        // via a stored/passed/returned `pointer` result or a `mut`/`take`/`dest` address argument.
        let slot_private = compute_private_slots(m, b, &addr_pl, scratch)?;

        let variant_cases = m
            .types
            .iter()
            .map(|r| match (&r.body, r.repr) {
                (RowBody::Variant(cs), rep) if !matches!(rep, Repr::Compact(_)) => {
                    Some(cs.len() as u32)
                }
                _ => None,
            })
            .collect();

        Ok(Self {
            m,
            b,
            ats,
            recipes,
            addr_pl,
            slot_private,
            addr_param_roots,
            init_consts,
            null_consts,
            bool_exprs,
            adds,
            subs,
            variant_cases,
        })
    }

    pub(super) fn is_private(&self, pl: &Pl) -> bool {
        pl.root < self.b.slots.len()
            && self.slot_private[pl.root]
            && !pl.steps.iter().any(|&(k, ..)| matches!(k, 6 | 7))
    }

    pub(super) fn is_direct_slot_or_param(&self, pl: &Pl) -> bool {
        (pl.root < self.b.slots.len() || self.addr_param_roots.contains(&pl.root))
            && !pl.steps.iter().any(|&(k, ..)| matches!(k, 6 | 7))
    }

    pub(super) fn apply_bool(&self, st: &mut State, cond: ValueId, truth: bool, depth: u8) {
        if depth == 0 {
            return;
        }
        let Some(expr) = self.bool_exprs[cond.index()] else {
            return;
        };
        match expr {
            BoolExpr::Not(inner) => self.apply_bool(st, inner, !truth, depth - 1),
            BoolExpr::And(a, b) => {
                if truth {
                    self.apply_bool(st, a, true, depth - 1);
                    self.apply_bool(st, b, true, depth - 1);
                }
            }
            BoolExpr::Or(a, b) => {
                if !truth {
                    self.apply_bool(st, a, false, depth - 1);
                    self.apply_bool(st, b, false, depth - 1);
                }
            }
            BoolExpr::CheckedOverflow {
                op: ArithOp::Add,
                left,
                right,
                result,
            } => {
                if !truth {
                    let l = self.term_of(left);
                    let r = self.term_of(right);
                    st.val.no_wrap_add.insert((result.0, l, r));
                    st.val.range_in.insert((l, r, Term::Val(result.0)));
                    st.val.add_le(l, Term::Val(result.0));
                    st.val.add_le(r, Term::Val(result.0));
                }
            }
            BoolExpr::CheckedOverflow {
                op: ArithOp::Sub,
                left,
                right,
                ..
            } => {
                if !truth {
                    st.val.add_le(self.term_of(right), self.term_of(left));
                }
            }
            BoolExpr::CheckedOverflow { .. } => {}
            BoolExpr::Cmp { op, left, right } => {
                let op = if truth { op } else { negate_cmp(op) };
                let ty = self.b.values[left.index()];
                match ty {
                    Ty::Ptr(_) => {
                        if op == CompareOp::Ne {
                            if self.null_consts[right.index()] {
                                st.val.non_null.insert(left.0);
                            } else if self.null_consts[left.index()] {
                                st.val.non_null.insert(right.0);
                            }
                        }
                    }
                    Ty::Scalar(Scalar::U8 | Scalar::U16 | Scalar::U32 | Scalar::U64) => {
                        let a = self.term_of(left);
                        let b = self.term_of(right);
                        match op {
                            CompareOp::Lt => st.val.add_lt(a, b),
                            CompareOp::Le => st.val.add_le(a, b),
                            CompareOp::Gt => st.val.add_lt(b, a),
                            CompareOp::Ge => st.val.add_le(b, a),
                            CompareOp::Eq => st.val.add_eq(a, b),
                            CompareOp::Ne => st.val.add_ne(a, b),
                        }
                    }
                    t if t.int().is_some() => {
                        let a = self.term_of(left);
                        let b = self.term_of(right);
                        match op {
                            CompareOp::Eq => st.val.add_eq(a, b),
                            CompareOp::Ne => st.val.add_ne(a, b),
                            _ => {}
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    pub(super) fn term_of(&self, v: ValueId) -> Term {
        self.init_consts[v.index()].map_or(Term::Val(v.0), Term::Const)
    }

    pub(super) fn deduce_cases(&self, st: &mut State) {
        let cvs: Vec<(u32, Pl, TypeId)> = st
            .mem
            .case_vals
            .iter()
            .map(|(&v, (pl, ty))| (v, pl.clone(), *ty))
            .collect();
        for &(v, ref pl, ty) in &cvs {
            let Some(n_cases) = self.variant_cases[ty.index()] else {
                continue;
            };
            if let Some(&k) = st.val.consts.get(&v)
                && k < u64::from(n_cases)
            {
                st.mem.cases.insert(pl.clone(), (ty, k as u32));
                continue;
            }
            // If all cases except one are ruled out by `Ne`, deduce the remaining case.
            if n_cases > 0 && n_cases <= 64 {
                let mut remaining = None;
                let mut count_rem = 0u32;
                for c in 0..n_cases {
                    if !st.val.has_ne(Term::Val(v), Term::Const(u64::from(c))) {
                        remaining = Some(c);
                        count_rem += 1;
                        if count_rem > 1 {
                            break;
                        }
                    }
                }
                if count_rem == 1
                    && let Some(c) = remaining
                {
                    st.mem.cases.insert(pl.clone(), (ty, c));
                }
            }
        }
        // Equality between two `CaseVal`s propagates known cases.
        for &(v1, ref pl1, ty1) in &cvs {
            for &(v2, ref pl2, ty2) in &cvs {
                if v1 == v2 || ty1 != ty2 {
                    continue;
                }
                let pair = if v1 < v2 {
                    (Term::Val(v1), Term::Val(v2))
                } else {
                    (Term::Val(v2), Term::Val(v1))
                };
                if st.val.eq.contains(&pair) {
                    if let Some(&(_, k)) = st.mem.cases.get(pl1) {
                        st.mem.cases.insert(pl2.clone(), (ty2, k));
                    } else if let Some(&(_, k)) = st.mem.cases.get(pl2) {
                        st.mem.cases.insert(pl1.clone(), (ty1, k));
                    }
                }
            }
        }
    }

    /// Kill memory facts per §4.2's three-clause rule for a write to `written`.
    pub(super) fn kill_write(&self, st: &mut State, written: AddressId, write_kind: WriteKind) {
        let w_pl = &self.addr_pl[written.index()];
        let w_priv = self.is_private(w_pl);
        let w_direct = self.is_direct_slot_or_param(w_pl);
        let w_ty = self.b.addresses[written.index()].ty;
        let w_untyped = !self.ats[written.index()].typed;

        // Kill `cases` and `case_vals`.
        let kills_variant = |p: &Pl, var_ty: TypeId| -> bool {
            if w_pl.root == p.root {
                if !overlap(w_pl, p) {
                    return false;
                }
                // Clause 1: a write strictly below `p` (into a `CaseField` of `p`) does not kill `Case(p, k)`.
                if is_strictly_below_variant(w_pl, p) {
                    return false;
                }
                return true;
            }
            if overlap(w_pl, p) {
                return true;
            }
            // Clause 3: different root. Distinct direct local slots and entry
            // address parameters do not share memory, nor does any private slot
            // share memory with a different root.
            if w_priv || self.is_private(p) || (w_direct && self.is_direct_slot_or_param(p)) {
                return false;
            }
            if w_untyped {
                return true;
            }
            match write_kind {
                WriteKind::SeqWord(_) => false,
                WriteKind::General => type_may_contain_row(self.m, w_ty, var_ty),
            }
        };
        st.mem
            .cases
            .retain(|p, &mut (var_ty, _)| !kills_variant(p, var_ty));
        st.mem
            .case_vals
            .retain(|_, (p, var_ty)| !kills_variant(p, *var_ty));

        // Kill `carrier_words`.
        let kills_carrier = |c_pl: &Pl, word: CarrierWord| -> bool {
            if w_pl.root == c_pl.root {
                if !overlap(w_pl, c_pl) {
                    return false;
                }
                if is_strictly_below_carrier(w_pl, c_pl, word) {
                    return false;
                }
                return true;
            }
            if overlap(w_pl, c_pl) {
                return true;
            }
            if w_priv || self.is_private(c_pl) || (w_direct && self.is_direct_slot_or_param(c_pl)) {
                return false;
            }
            if w_untyped {
                return true;
            }
            match write_kind {
                WriteKind::SeqWord(sw) => {
                    matches!(
                        (sw, word),
                        (SeqWord::Len, CarrierWord::Len) | (SeqWord::Cap, CarrierWord::Cap)
                    )
                }
                WriteKind::General => type_may_contain_carrier(self.m, w_ty),
            }
        };
        st.mem
            .carrier_words
            .retain(|(c_pl, word), _| !kills_carrier(c_pl, *word));
        if w_pl.root < self.b.slots.len() && self.slot_private[w_pl.root] {
            st.mem.slot_u64.remove(&w_pl.root);
        }
    }

    pub(super) fn kill_call(&self, st: &mut State, call: &CallSite) {
        // Clause 2: a call kills every non-private memory fact.
        st.mem.cases.retain(|p, _| self.is_private(p));
        st.mem.case_vals.retain(|_, (p, _)| self.is_private(p));
        st.mem
            .carrier_words
            .retain(|(c_pl, _), _| self.is_private(c_pl));

        // Clause 1: mut / take / dest address arguments also kill overlapping facts.
        let sig = &self.m.signatures[call.signature.index()];
        let args = call.args.get(&self.b.pools.args).unwrap_or_default();
        let skip = usize::from(matches!(call.callee, Callee::Closure(_)));
        let params = sig
            .dest
            .map(|ty| Param::Address {
                place: PlaceTy::Declared(ty),
                loan: Loan::Mut,
            })
            .into_iter()
            .chain(sig.params.iter().skip(skip).copied());
        for (a, p) in args.iter().zip(params) {
            if let (
                Arg::Address(addr),
                Param::Address {
                    loan: Loan::Mut | Loan::Take,
                    ..
                },
            ) = (*a, p)
            {
                self.kill_write(st, addr, WriteKind::General);
            }
        }
    }

    pub(super) fn step_inst(&self, st: &mut State, inst: &Inst) {
        match *inst {
            Inst::Const { result, bits } => {
                if self.b.values[result.index()].int().is_some() {
                    st.val.add_const(result.0, bits);
                }
            }
            Inst::Binary {
                result,
                op,
                left,
                right,
                ..
            } if self.b.values[result.index()] == Ty::Scalar(Scalar::U64) => {
                let (l, r, res) = (self.term_of(left), self.term_of(right), Term::Val(result.0));
                match op {
                    BinaryOp::Add => {
                        st.val.no_wrap_add.insert((result.0, l, r));
                        st.val.range_in.insert((l, r, res));
                        st.val.add_le(l, res);
                        st.val.add_le(r, res);
                    }
                    BinaryOp::Sub => {
                        st.val.add_le(r, l);
                        st.val.add_le(res, l);
                        st.val.range_in.insert((r, res, l));
                    }
                    BinaryOp::Min => {
                        st.val.add_le(res, l);
                        st.val.add_le(res, r);
                    }
                    BinaryOp::Max => {
                        st.val.add_le(l, res);
                        st.val.add_le(r, res);
                    }
                    BinaryOp::BitAnd => {
                        st.val.add_le(res, l);
                        st.val.add_le(res, r);
                    }
                    BinaryOp::Rem => {
                        st.val.add_lt(res, r);
                    }
                    BinaryOp::Shr => {
                        st.val.add_le(res, l);
                    }
                    _ => {}
                }
            }
            Inst::Read {
                result,
                address,
                mode: ReadMode::Bits | ReadMode::Take,
            } => {
                let info = &self.b.addresses[address.index()];
                let steps = info.steps.get(&self.b.pools.steps).unwrap_or_default();
                if let Some(&Step::Seq(w @ (SeqWord::Len | SeqWord::Cap))) = steps.last() {
                    let c_pl = carrier_prefix(&self.addr_pl[address.index()]);
                    let cw = match w {
                        SeqWord::Len => CarrierWord::Len,
                        SeqWord::Cap => CarrierWord::Cap,
                        SeqWord::Data => unreachable!("matched Len or Cap above"),
                    };
                    let set = st.mem.carrier_words.entry((c_pl, cw)).or_default();
                    for &existing in set.iter() {
                        st.val.add_eq(Term::Val(result.0), existing);
                    }
                    set.insert(Term::Val(result.0));
                } else if self.b.values[result.index()] == Ty::Scalar(Scalar::U64) {
                    let pl = &self.addr_pl[address.index()];
                    if pl.root < self.b.slots.len()
                        && self.slot_private[pl.root]
                        && pl.steps.is_empty()
                        && self.b.slots[pl.root] == PlaceTy::Value(Ty::Scalar(Scalar::U64))
                    {
                        let set = st.mem.slot_u64.entry(pl.root).or_default();
                        for &existing in set.iter() {
                            st.val.add_eq(Term::Val(result.0), existing);
                        }
                        set.insert(Term::Val(result.0));
                    }
                }
            }
            Inst::Store { address, value } => {
                let info = &self.b.addresses[address.index()];
                let steps = info.steps.get(&self.b.pools.steps).unwrap_or_default();
                if let Some(&Step::Seq(w)) = steps.last() {
                    self.kill_write(st, address, WriteKind::SeqWord(w));
                    if let SeqWord::Len | SeqWord::Cap = w {
                        let c_pl = carrier_prefix(&self.addr_pl[address.index()]);
                        let cw = match w {
                            SeqWord::Len => CarrierWord::Len,
                            SeqWord::Cap => CarrierWord::Cap,
                            SeqWord::Data => unreachable!("matched Len or Cap above"),
                        };
                        let mut set = BTreeSet::new();
                        set.insert(self.term_of(value));
                        st.mem.carrier_words.insert((c_pl, cw), set);
                    }
                } else {
                    self.kill_write(st, address, WriteKind::General);
                    let pl = &self.addr_pl[address.index()];
                    if pl.root < self.b.slots.len()
                        && self.slot_private[pl.root]
                        && pl.steps.is_empty()
                        && self.b.slots[pl.root] == PlaceTy::Value(Ty::Scalar(Scalar::U64))
                    {
                        let mut set = BTreeSet::new();
                        set.insert(self.term_of(value));
                        st.mem.slot_u64.insert(pl.root, set);
                    }
                }
            }
            Inst::StorageLive { slot } | Inst::StorageDead { slot } => {
                st.mem.slot_u64.remove(&slot.index());
            }
            Inst::Case { result, address } => {
                if let PlaceTy::Declared(ty) = self.b.addresses[address.index()].ty {
                    let pl = self.addr_pl[address.index()].clone();
                    if let Some(&(_, k)) = st.mem.cases.get(&pl) {
                        st.val.add_const(result.0, u64::from(k));
                    }
                    st.mem.case_vals.insert(result.0, (pl, ty));
                }
            }
            Inst::Convert {
                result,
                operand,
                mode: ConvertMode::Widen,
                ..
            } => {
                if let (Some((false, _)), Some((false, _))) = (
                    self.b.values[operand.index()].int(),
                    self.b.values[result.index()].int(),
                ) && let Some(cv) = st.mem.case_vals.get(&operand.0).cloned()
                {
                    st.mem.case_vals.insert(result.0, cv);
                }
            }
            Inst::SetCase { address, case } => {
                self.kill_write(st, address, WriteKind::General);
                if let PlaceTy::Declared(ty) = self.b.addresses[address.index()].ty {
                    let pl = self.addr_pl[address.index()].clone();
                    st.mem.cases.insert(pl, (ty, case));
                }
            }
            Inst::Copy { to, .. } | Inst::Move { to, .. } => {
                self.kill_write(st, to, WriteKind::General);
            }
            Inst::Drop { address, ty, .. } => {
                self.kill_write(st, address, WriteKind::General);
                if self
                    .recipes
                    .get(ty.index())
                    .and_then(|r| r.drop.as_ref())
                    .is_some_and(|d| d.finalizer.is_some())
                {
                    st.mem.cases.retain(|p, _| self.is_private(p));
                    st.mem.case_vals.retain(|_, (p, _)| self.is_private(p));
                    st.mem
                        .carrier_words
                        .retain(|(c_pl, _), _| self.is_private(c_pl));
                }
            }
            Inst::Closure { to: address, .. }
            | Inst::PutLanes { to: address, .. }
            | Inst::PromoteFrame { carrier: address } => {
                self.kill_write(st, address, WriteKind::General);
            }
            Inst::Grow { carrier, .. } => {
                self.kill_write(st, carrier, WriteKind::General);
            }
            Inst::Carrier { to, kind } => {
                self.kill_write(st, to, WriteKind::General);
                let c_pl = self.addr_pl[to.index()].clone();
                match kind {
                    CarrierKind::Empty | CarrierKind::MapStrongEmpty => {
                        let mut len_set = BTreeSet::new();
                        len_set.insert(Term::Const(0));
                        st.mem
                            .carrier_words
                            .insert((c_pl.clone(), CarrierWord::Len), len_set);
                    }
                    CarrierKind::Block { len, capacity, .. }
                    | CarrierKind::Frame { len, capacity, .. } => {
                        let mut ls = BTreeSet::new();
                        ls.insert(self.term_of(len));
                        let mut cs = BTreeSet::new();
                        cs.insert(self.term_of(capacity));
                        st.mem
                            .carrier_words
                            .insert((c_pl.clone(), CarrierWord::Len), ls);
                        st.mem.carrier_words.insert((c_pl, CarrierWord::Cap), cs);
                    }
                    CarrierKind::Static { len, .. } => {
                        let mut ls = BTreeSet::new();
                        ls.insert(Term::Const(len));
                        let mut cs = BTreeSet::new();
                        cs.insert(Term::Const(0));
                        st.mem
                            .carrier_words
                            .insert((c_pl.clone(), CarrierWord::Len), ls);
                        st.mem.carrier_words.insert((c_pl, CarrierWord::Cap), cs);
                    }
                    _ => {}
                }
            }
            Inst::Call { call } => {
                self.kill_call(st, &self.b.calls[call.index()]);
            }
            _ => {}
        }
    }
}
