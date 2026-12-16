use super::*;
use hirsel_core_ir::{ArithMode, ArithOp};

impl<'c, 'a> Cx<'c, 'a, '_> {
    pub(super) fn compare_places(
        &mut self,
        t: TyId,
        op: CompareOp,
        l: Option<ValueId>,
        r: Option<ValueId>,
        n: NodeId,
    ) -> Result<Option<ValueId>, &'static str> {
        let t = match self.t.kind(t) {
            TyKind::View(x) => *x,
            _ => t,
        };
        let derived = has_param(&self.t, t) || self.comparable(t, 0).is_err();
        if derived {
            if let Some(item) = self.walked_list(t) {
                let equality = matches!(op, CompareOp::Eq | CompareOp::Ne);
                let Some(order) = self.list_order(t, item, [l, r], equality, n) else {
                    return Ok(None);
                };
                return Ok(self
                    .konst(Ty::Scalar(Scalar::I8), 0, n)
                    .map(|zero| self.list_compare(op, order, zero, n)));
            }
            self.charge_derived(t, l, r, n);
        }
        if derived && matches!(op, CompareOp::Eq | CompareOp::Ne) {
            let value = self.key_operation(key_glue::KeyOp::Equal, t, &[l, r], n);
            return Ok(if op == CompareOp::Ne {
                value.map(|operand| {
                    let result = self.value(Ty::Scalar(Scalar::Bool));
                    self.inst(
                        Inst::Unary {
                            result,
                            op: UnaryOp::Not,
                            operand,
                            fail: None,
                        },
                        n,
                    );
                    result
                })
            } else {
                value
            });
        }
        if derived {
            return Ok(self.key_operation(key_glue::KeyOp::Ordered(op), t, &[l, r], n));
        }
        let (Some(l), Some(r)) = (l, r) else {
            return Ok(None);
        };
        if !self.live() {
            return Ok(None);
        }
        let Some(place) = self.place_of(t, n) else {
            let eq = matches!(op, CompareOp::Eq | CompareOp::Le | CompareOp::Ge);
            return Ok(self.konst(Ty::Scalar(Scalar::Bool), u64::from(eq), n));
        };
        let eq_only = matches!(op, CompareOp::Eq | CompareOp::Ne);
        let ordering = self.walk_places(t, place, l, r, eq_only, n);
        let zero = self.konst(Ty::Scalar(Scalar::I8), 0, n);
        let result = self.value(Ty::Scalar(Scalar::Bool));
        if let Some(zero) = zero {
            self.inst(
                Inst::Compare {
                    result,
                    op,
                    left: ordering,
                    right: zero,
                },
                n,
            );
        }
        Ok(Some(result))
    }

    fn walk_places(
        &mut self,
        t: TyId,
        place: PlaceTy,
        l: ValueId,
        r: ValueId,
        eq_only: bool,
        n: NodeId,
    ) -> ValueId {
        let ord = Ty::Scalar(Scalar::I8);
        let join = self.new_block(&[ord]);
        let a = self.address(AddressBase::Value(l), &[], place, n);
        let b = self.address(AddressBase::Value(r), &[], place, n);
        self.walk(a, b, t, join, eq_only, n);
        let zero = self.konst(ord, 0, n);
        if let Some(zero) = zero {
            self.jump(join, &[zero], n);
        }
        self.start(join);
        self.block_params(join)[0]
    }

    pub(super) fn order_compare(
        &mut self,
        t: TyId,
        l: Option<ValueId>,
        r: Option<ValueId>,
        result: TyId,
        n: NodeId,
    ) -> Option<ValueId> {
        let id = match self.rep(result) {
            Ok(Rep::Place(id)) => id,
            Ok(_) => return None,
            Err(what) => {
                self.gap(n, what);
                return None;
            }
        };
        let t = match self.t.kind(t) {
            TyKind::View(x) => *x,
            _ => t,
        };
        let ord = Ty::Scalar(Scalar::I8);
        let word = t == UNIT || value_ty(&self.t, t).ok().flatten().is_some() || self.word_like(t);
        let derived = !word && (has_param(&self.t, t) || self.comparable(t, 0).is_err());
        let (left, right) = if derived {
            let ordering = if let Some(item) = self.walked_list(t) {
                self.list_order(t, item, [l, r], false, n)?
            } else {
                self.charge_derived(t, l, r, n);
                self.key_operation(key_glue::KeyOp::Order, t, &[l, r], n)?
            };
            (ordering, self.konst(ord, 0, n)?)
        } else if t == UNIT {
            let zero = self.konst(ord, 0, n)?;
            (zero, zero)
        } else if word {
            (l?, r?)
        } else {
            let (l, r) = (l?, r?);
            if !self.live() {
                return None;
            }
            match self.place_of(t, n) {
                Some(place) => (
                    self.walk_places(t, place, l, r, false, n),
                    self.konst(ord, 0, n)?,
                ),
                None => {
                    let zero = self.konst(ord, 0, n)?;
                    (zero, zero)
                }
            }
        };
        if !self.live() {
            return None;
        }
        self.order_of(left, right, id, result, n)
    }

    fn comparable(&mut self, t: TyId, depth: u32) -> Result<(), &'static str> {
        const NOT: &str = "comparison of this type is not built";
        if depth > 64 {
            return Err(NOT);
        }
        match self.t.kind(t).clone() {
            TyKind::Scalar(_) | TyKind::Unit => Ok(()),
            TyKind::Tuple(xs) => xs.iter().try_for_each(|&x| self.comparable(x, depth + 1)),
            TyKind::View(x) | TyKind::Anchored(x, _) => self.comparable(x, depth + 1),
            TyKind::Adt(d, args) => {
                let decl = &self.p.decls[d.index()];
                if self.text_like(t) || self.word_like(t) || self.is_text(t) {
                    return Ok(());
                }
                if decl.role.is_some() || decl.compact.is_some() {
                    return Err(NOT);
                }
                let fields: Vec<TyId> = match &decl.body {
                    DeclBody::Record(fs) => fs.iter().map(|f| f.ty).collect(),
                    DeclBody::Variant(cs) => cs
                        .iter()
                        .flat_map(|c| c.fields.iter().map(|f| f.ty))
                        .collect(),
                    DeclBody::Alias(_) => return Err(NOT),
                };
                self.rep(t).map(|_| ()).map_err(|_| NOT)?;
                for f in fields {
                    let f = subst(&mut self.t, f, &args);
                    self.comparable(f, depth + 1)?;
                }
                Ok(())
            }
            _ => Err(NOT),
        }
    }

    fn place_of(&mut self, t: TyId, n: NodeId) -> Option<PlaceTy> {
        match self.rep_at(t, n)? {
            Rep::None => None,
            Rep::Scalar(s) => Some(PlaceTy::Value(s)),
            Rep::Place(id) => Some(PlaceTy::Declared(id)),
        }
    }

    fn walk(
        &mut self,
        a: AddressId,
        b: AddressId,
        t: TyId,
        join: BlockId,
        eq_only: bool,
        n: NodeId,
    ) {
        if !self.live() {
            return;
        }
        match self.t.kind(t).clone() {
            TyKind::Unit => {}
            TyKind::Scalar(s) => {
                let (x, y) = (
                    self.read_bits(a, Ty::Scalar(s), n),
                    self.read_bits(b, Ty::Scalar(s), n),
                );
                self.scalars(x, y, join, eq_only, n);
            }
            TyKind::Anchored(x, _) => self.walk(a, b, x, join, eq_only, n),
            TyKind::View(x) => self.walk(a, b, x, join, eq_only, n),
            TyKind::Tuple(xs) => {
                for (i, x) in xs.into_iter().enumerate() {
                    self.component(a, b, Step::Field(i as u32), x, join, eq_only, n);
                }
            }
            TyKind::Adt(..) if self.text_like(t) => {
                let x = self.carrier(a, n);
                let y = self.carrier(b, n);
                self.bytes(x, y, join, n);
            }
            TyKind::Adt(..) if self.is_text(t) => {
                if let (Some(x), Some(y)) = (self.text_bytes(a, n), self.text_bytes(b, n)) {
                    self.bytes(x, y, join, n);
                }
            }
            TyKind::Adt(..) if self.word_like(t) => {
                let u64t = Ty::Scalar(Scalar::U64);
                let word_ty = match self.rep(t) {
                    Ok(Rep::Scalar(ty)) => ty,
                    _ => u64t,
                };
                let (mut x, mut y) = (self.read_bits(a, word_ty, n), self.read_bits(b, word_ty, n));
                if matches!(word_ty, Ty::Ptr(_)) {
                    for v in [&mut x, &mut y] {
                        let bits = self.value(u64t);
                        self.inst(
                            Inst::Convert {
                                result: bits,
                                flag: None,
                                operand: *v,
                                mode: ConvertMode::PtrToInt,
                            },
                            n,
                        );
                        *v = bits;
                    }
                }
                self.scalars(x, y, join, eq_only, n);
            }
            TyKind::Adt(d, args) => {
                let (a, b) = match self.rep(t) {
                    Ok(Rep::Place(id)) if self.e.by_block(id) => (
                        self.fields_of(AddressBase::Address(a), id, n),
                        self.fields_of(AddressBase::Address(b), id, n),
                    ),
                    _ => (a, b),
                };
                self.walk_nominal(a, b, d, &args, join, eq_only, n)
            }
            _ => unreachable!("refused by comparable"),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn walk_nominal(
        &mut self,
        a: AddressId,
        b: AddressId,
        d: DeclId,
        args: &[TyId],
        join: BlockId,
        eq_only: bool,
        n: NodeId,
    ) {
        let decl = &self.p.decls[d.index()];
        let (a, b) = if super::ordered_codec::is_desc(&decl.path) {
            (b, a)
        } else {
            (a, b)
        };
        match decl.body.clone() {
            DeclBody::Record(fs) => {
                for (i, f) in fs.iter().enumerate() {
                    let x = subst(&mut self.t, f.ty, args);
                    self.component(a, b, Step::Field(i as u32), x, join, eq_only, n);
                }
            }
            DeclBody::Variant(cs) => {
                let u32t = Ty::Scalar(Scalar::U32);
                let (ta, tb) = (self.value(u32t), self.value(u32t));
                self.inst(
                    Inst::Case {
                        result: ta,
                        address: a,
                    },
                    n,
                );
                self.inst(
                    Inst::Case {
                        result: tb,
                        address: b,
                    },
                    n,
                );
                self.scalars(ta, tb, join, eq_only, n);
                let after = self.new_block(&[]);
                for (k, c) in cs.iter().enumerate() {
                    let tys: Vec<TyId> = c
                        .fields
                        .iter()
                        .map(|f| subst(&mut self.t, f.ty, args))
                        .collect();
                    if tys.iter().all(|&x| self.place_of(x, n).is_none()) {
                        continue;
                    }
                    let Some(kv) = self.konst(u32t, k as u64, n) else {
                        return;
                    };
                    let is = self.value(Ty::Scalar(Scalar::Bool));
                    self.inst(
                        Inst::Compare {
                            result: is,
                            op: CompareOp::Eq,
                            left: ta,
                            right: kv,
                        },
                        n,
                    );
                    let (yes, next) = (self.new_block(&[]), self.new_block(&[]));
                    let (ye, ne) = (self.edge(yes, &[]), self.edge(next, &[]));
                    self.end(
                        Terminator::Branch {
                            condition: is,
                            yes: ye,
                            no: ne,
                        },
                        Some(n),
                    );
                    self.start(yes);
                    let mut fields = Vec::new();
                    for (j, x) in tys.into_iter().enumerate() {
                        let Some(place) = self.place_of(x, n) else {
                            continue;
                        };
                        let step = Step::CaseField {
                            case: k as u32,
                            field: j as u32,
                        };
                        let fa = self.address(AddressBase::Address(a), &[step], place, n);
                        let fb = self.address(AddressBase::Address(b), &[step], place, n);
                        fields.push((fa, fb, x));
                    }
                    for (fa, fb, x) in fields {
                        self.walk(fa, fb, x, join, eq_only, n);
                    }
                    self.jump(after, &[], n);
                    self.start(next);
                }
                self.jump(after, &[], n);
                self.start(after);
            }
            DeclBody::Alias(_) => unreachable!("refused by comparable"),
        }
    }

    fn text_like(&self, t: TyId) -> bool {
        match self.t.kind(t) {
            TyKind::Adt(d, args) => match self.p.decls[d.index()].role {
                Some(Role::String) => true,
                Some(Role::List) => matches!(self.t.kind(args[0]), TyKind::Scalar(Scalar::U8)),
                _ => false,
            },
            _ => false,
        }
    }

    pub(super) fn word_like(&self, t: TyId) -> bool {
        matches!(self.t.kind(t), TyKind::Adt(d, _)
            if matches!(self.p.decls[d.index()].role, Some(Role::Unique | Role::Site | Role::StaticFn)))
    }

    fn is_text(&self, t: TyId) -> bool {
        matches!(self.t.kind(self.bare(t)), TyKind::Adt(d, _)
            if self.p.decls[d.index()].role == Some(Role::Text))
    }
    fn carrier(&mut self, at: AddressId, n: NodeId) -> [ValueId; 2] {
        let PlaceTy::Declared(carrier) = self.b.addresses[at.index()].ty else {
            unreachable!("a byte carrier is a declared sequence row")
        };
        let header = self.pointer(at, n);
        [
            self.carrier_word(header, carrier, SeqWord::Data, n),
            self.carrier_word(header, carrier, SeqWord::Len, n),
        ]
    }
    fn text_bytes(&mut self, at: AddressId, n: NodeId) -> Option<[ValueId; 2]> {
        let header = self.pointer(at, n);
        let (blob, at, w) = self.locator(header, n)?;
        let len = self.word_in(blob, at, w, n)?;
        let data = self.add(at, w, n);
        let byte = PlaceTy::Value(Ty::Scalar(Scalar::U8));
        let byte_ptr = self.e.place_ptr(byte);
        let zero = self.u64k(0, n)?;
        let nonempty = self.test(CompareOp::Ne, len, zero, n);
        let has = self.new_block(&[]);
        let empty = self.new_block(&[]);
        let join = self.new_block(&[byte_ptr]);
        self.branch(nonempty, has, empty, n);
        self.start(empty);
        let null = self.konst(byte_ptr, 0, n)?;
        self.jump(join, &[null], n);
        self.start(has);
        let bytes = self.byte_at(blob, data, byte, n)?;
        let ptr = self.pointer(bytes, n);
        self.jump(join, &[ptr], n);
        self.start(join);
        Some([self.block_params(join)[0], len])
    }
    fn bytes(&mut self, a: [ValueId; 2], b: [ValueId; 2], join: BlockId, n: NodeId) {
        if self.steps_in_source {
            let (both, _) = self.list_arith(ArithOp::Add, ArithMode::Wrapping, a[1], b[1], n);
            if self
                .charge_work(hirsel_core_ids::work_steps::table::COPY, both, n)
                .is_none()
            {
                return;
            }
        }
        let args: Vec<Arg> = a.into_iter().chain(b).map(Arg::Value).collect();
        let arg_tys: Vec<Option<Ty>> = a
            .into_iter()
            .chain(b)
            .map(|v| Some(self.b.values[v.index()]))
            .collect();
        let op = hirsel_core_ir::RtOp::CompareBytes;
        let signature = self.e.rt_call_signature(op, &arg_tys, None, None);
        let args = PoolRange::push(&mut self.b.pools.args, args);
        let ord = self.value(Ty::Scalar(Scalar::I8));
        let results = PoolRange::push(&mut self.b.pools.values, [ord]);
        self.b.calls.push(CallSite {
            callee: Callee::Runtime(op),
            signature,
            args,
            results,
            fail: None,
            cold: false,
        });
        let call = CallId(self.b.calls.len() as u32 - 1);
        self.inst(Inst::Call { call }, n);
        let Some(zero) = self.konst(Ty::Scalar(Scalar::I8), 0, n) else {
            return;
        };
        let c = self.value(Ty::Scalar(Scalar::Bool));
        self.inst(
            Inst::Compare {
                result: c,
                op: CompareOp::Ne,
                left: ord,
                right: zero,
            },
            n,
        );
        let next = self.new_block(&[]);
        let (ye, ne) = (self.edge(join, &[ord]), self.edge(next, &[]));
        self.end(
            Terminator::Branch {
                condition: c,
                yes: ye,
                no: ne,
            },
            Some(n),
        );
        self.start(next);
    }

    #[allow(clippy::too_many_arguments)]
    fn component(
        &mut self,
        a: AddressId,
        b: AddressId,
        step: Step,
        x: TyId,
        join: BlockId,
        eq_only: bool,
        n: NodeId,
    ) {
        let Some(place) = self.place_of(x, n) else {
            return;
        };
        let fa = self.address(AddressBase::Address(a), &[step], place, n);
        let fb = self.address(AddressBase::Address(b), &[step], place, n);
        self.walk(fa, fb, x, join, eq_only, n);
    }

    fn scalars(&mut self, x: ValueId, y: ValueId, join: BlockId, eq_only: bool, n: NodeId) {
        let ord = Ty::Scalar(Scalar::I8);
        let tests: &[(CompareOp, u64)] = if eq_only {
            &[(CompareOp::Ne, 1)]
        } else {
            &[(CompareOp::Lt, 0xff), (CompareOp::Gt, 1)]
        };
        for &(op, bits) in tests {
            let Some(k) = self.konst(ord, bits, n) else {
                return;
            };
            let c = self.value(Ty::Scalar(Scalar::Bool));
            self.inst(
                Inst::Compare {
                    result: c,
                    op,
                    left: x,
                    right: y,
                },
                n,
            );
            let next = self.new_block(&[]);
            let (ye, ne) = (self.edge(join, &[k]), self.edge(next, &[]));
            self.end(
                Terminator::Branch {
                    condition: c,
                    yes: ye,
                    no: ne,
                },
                Some(n),
            );
            self.start(next);
        }
    }

    fn walked_list(&mut self, t: TyId) -> Option<TyId> {
        if !self.steps_in_source || !self.live() {
            return None;
        }
        let TyKind::Adt(d, args) = self.t.kind(self.bare(t)) else {
            return None;
        };
        if self.p.decls[d.index()].role != Some(Role::List) {
            return None;
        }
        let item = args[0];
        if has_param(&self.t, t)
            || matches!(self.rep(item).ok()?, Rep::None | Rep::Scalar(Ty::Ptr(_)))
        {
            return None;
        }
        matches!(self.rep(t).ok()?, Rep::Place(_)).then_some(item)
    }

    fn list_order(
        &mut self,
        t: TyId,
        item: TyId,
        [l, r]: [Option<ValueId>; 2],
        equality: bool,
        n: NodeId,
    ) -> Option<ValueId> {
        let (l, r) = (l?, r?);
        let u = Ty::Scalar(Scalar::U64);
        let ord = Ty::Scalar(Scalar::I8);
        let zero = self.konst(u, 0, n)?;
        let one = self.konst(u, 1, n)?;
        let equal = self.konst(ord, 0, n)?;
        let carrier = self.list_carrier(item, n)?;
        let a = self.carrier_word(l, carrier, SeqWord::Len, n);
        let b = self.carrier_word(r, carrier, SeqWord::Len, n);
        let shorter = self.value(u);
        self.inst(
            Inst::Binary {
                result: shorter,
                op: BinaryOp::Min,
                left: a,
                right: b,
                fail: None,
            },
            n,
        );
        let header = self.layout_size(t, true, n)?;
        let width = self.layout_size(item, true, n)?;
        let add = |cx: &mut Self, x, y| cx.list_arith(ArithOp::Add, ArithMode::Wrapping, x, y, n).0;
        let base = add(self, header, one);
        let per = add(self, width, one);
        let position = |cx: &mut Self, i| {
            let bytes = cx
                .list_arith(ArithOp::Mul, ArithMode::Wrapping, i, per, n)
                .0;
            add(cx, base, bytes)
        };
        let units = position(self, shorter);
        let row = self.open_span("work_open_walk", units, n)?;
        // The list itself used to enter the recursive walk once, even on
        // a length mismatch. Child entries still run the checked walk.
        if let Rep::Place(list) = self.rep(t).ok()?
            && super::depth_steps::reaches_itself(&self.e.module.types, list)
        {
            self.source_step(n);
            self.settle_span(row, zero, false, n)?;
        }
        let head = self.new_block(&[u]);
        let second = self.new_block(&[]);
        let body = self.new_block(&[]);
        let end = self.new_block(&[]);
        let early = self.new_block(&[ord]);
        let result = self.new_block(&[ord]);
        if equality {
            let mismatch = self.new_block(&[]);
            let lengths_match = self.new_block(&[]);
            let same = self.list_compare(CompareOp::Eq, a, b, n);
            self.list_branch(same, lengths_match, mismatch, n);
            self.start(mismatch);
            self.settle_span(row, zero, true, n)?;
            let different = self.konst(ord, 1, n)?;
            self.jump(result, &[different], n);
            self.start(lengths_match);
        }
        self.jump(head, &[zero], n);
        self.start(head);
        let i = self.block_params(head)[0];
        let more = self.list_compare(CompareOp::Lt, i, a, n);
        self.list_branch(more, second, end, n);
        self.start(second);
        let more = self.list_compare(CompareOp::Lt, i, b, n);
        self.list_branch(more, body, end, n);
        self.start(body);
        let next = add(self, i, one);
        let through = position(self, next);
        let place = self.place_of(item, n);
        let before = position(self, i);
        if matches!(place, Some(PlaceTy::Declared(_))) {
            // Settle just the prefix before nested work. A wide item can
            // span several offers, so its end cannot be settled here.
            self.span_cover(row, before, n)?;
            self.settle_span(row, before, false, n)?;
        } else {
            self.span_cover(row, through, n)?;
        }
        if let Some(place) = place {
            for header in [l, r] {
                let current = self.carrier_word(header, carrier, SeqWord::Len, n);
                let fits = self.list_compare(CompareOp::Lt, i, current, n);
                self.require_invariant(fits, n);
            }
            let left = self.element_address(item, l, carrier, i, place, n)?;
            let right = self.element_address(item, r, carrier, i, place, n)?;
            match place {
                PlaceTy::Value(word) => {
                    let x = self.read_bits(left, word, n);
                    let y = self.read_bits(right, word, n);
                    self.scalars(x, y, early, equality, n);
                }
                PlaceTy::Declared(_) => {
                    // Child glue may itself be metered. No partial result is
                    // published while it runs, and its window can change.
                    let args = [Some(self.pointer(left, n)), Some(self.pointer(right, n))];
                    let op = if equality {
                        key_glue::KeyOp::Equal
                    } else {
                        key_glue::KeyOp::Order
                    };
                    let answer = self.key_operation(op, item, &args, n)?;
                    self.settle_span(row, before, false, n)?;
                    self.span_cover(row, through, n)?;
                    if equality {
                        let yes = self.konst(Ty::Scalar(Scalar::Bool), 1, n)?;
                        self.scalars(answer, yes, early, true, n);
                    } else {
                        self.scalars(answer, equal, early, false, n);
                    }
                }
            }
        }
        self.jump(head, &[next], n);
        self.start(early);
        let diff = self.block_params(early)[0];
        self.settle_span(row, through, true, n)?;
        self.jump(result, &[diff], n);
        self.start(end);
        self.settle_span(row, units, false, n)?;
        if !equality {
            self.scalars(a, b, result, false, n);
        }
        self.jump(result, &[equal], n);
        self.start(result);
        Some(self.block_params(result)[0])
    }

    fn charge_derived(&mut self, t: TyId, l: Option<ValueId>, r: Option<ValueId>, n: NodeId) {
        if !self.steps_in_source || !self.live() {
            return;
        }
        let u64_ = Ty::Scalar(Scalar::U64);
        let walk = hirsel_core_ids::work_steps::table::WALK;
        let Some(one) = self.konst(u64_, 1, n) else {
            return;
        };
        let Some(size) = self.layout_size(t, true, n) else {
            return;
        };
        let (mut units, _) = self.list_arith(ArithOp::Add, ArithMode::Wrapping, size, one, n);
        let item = match self.t.kind(self.bare(t)) {
            TyKind::Adt(d, args) if self.p.decls[d.index()].role == Some(Role::List) => {
                Some(args[0])
            }
            _ => None,
        };
        if let (Some(item), Some(l), Some(r)) = (item, l, r)
            && let Some(carrier) = self.list_carrier(item, n)
            && let Some(each) = self.layout_size(item, true, n)
        {
            let a = self.carrier_word(l, carrier, SeqWord::Len, n);
            let b = self.carrier_word(r, carrier, SeqWord::Len, n);
            let shorter = self.value(u64_);
            self.inst(
                Inst::Binary {
                    result: shorter,
                    op: BinaryOp::Min,
                    left: a,
                    right: b,
                    fail: None,
                },
                n,
            );
            let (each, _) = self.list_arith(ArithOp::Add, ArithMode::Wrapping, each, one, n);
            let (elements, _) =
                self.list_arith(ArithOp::Mul, ArithMode::Wrapping, shorter, each, n);
            units = self
                .list_arith(ArithOp::Add, ArithMode::Wrapping, units, elements, n)
                .0;
        }
        let _ = self.charge_work(walk, units, n);
    }
}
