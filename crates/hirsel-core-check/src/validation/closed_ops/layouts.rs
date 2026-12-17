use super::*;
use layout::{Encoding, SigRef, Tag};

impl Graph<'_> {
    fn leaf(&mut self, field: &FieldTy) -> u32 {
        if let FieldTy::Inline(t) = field {
            return t.0;
        }
        if let Some(id) = self.interned.get(field) {
            return *id;
        }
        let id = (self.types + self.pointers + self.leaves.len()) as u32;
        self.interned.insert(field.clone(), id);
        self.leaves.push(field.clone());
        id
    }

    fn pointer(&self, pt: PtId) -> Result<u32> {
        Ok(
            match self.m.pointees.get(pt.index()).ok_or("Layout.Pointer")? {
                Pointee::Place(PlaceTy::Declared(t)) => t.0,
                Pointee::PackEntry(_) => return Err("Layout.PackEntry".into()),
                _ => self.types as u32 + pt.0,
            },
        )
    }

    pub(super) fn value(&self, out: &mut Wire, ty: Ty) -> Result<()> {
        match ty {
            Ty::Scalar(s) => {
                out.b(0);
                out.b(s as u8);
            }
            Ty::Ptr(pt) => {
                out.b(1);
                out.u(self.pointer(pt)?);
            }
            Ty::Vector(v) => {
                out.b(2);
                out.b(v as u8);
            }
        }
        Ok(())
    }

    pub(super) fn slot(&self, out: &mut Wire, ty: PlaceTy) -> Result<()> {
        match ty {
            PlaceTy::Value(ty) => {
                out.b(0);
                self.value(out, ty)?;
            }
            PlaceTy::Declared(t) => {
                out.b(1);
                out.u(t.0);
            }
        }
        Ok(())
    }

    pub(super) fn signature(&self, out: &mut Wire, sig: &Signature) -> Result<()> {
        out.option(sig.dest.map(|id| id.0));
        out.count(sig.params.len())?;
        let mode = |loan| match loan {
            Loan::View => 1,
            Loan::Mut => 2,
            Loan::Take => 3,
        };
        for &param in &sig.params {
            match param {
                Param::Value(ty) => {
                    out.b(0);
                    self.value(out, ty)?;
                }
                Param::Address { place, loan } => {
                    out.b(mode(loan));
                    self.slot(out, place)?;
                }
                Param::Own(pt) => {
                    out.b(4);
                    self.slot(out, PlaceTy::Value(Ty::Ptr(pt)))?;
                }
                Param::Borrow { pt, loan } => {
                    out.b(mode(loan));
                    self.slot(out, PlaceTy::Value(Ty::Ptr(pt)))?;
                }
            }
        }
        out.count(sig.results.len())?;
        for result in &sig.results {
            self.value(out, result.ty())?;
        }
        Ok(())
    }

    pub(super) fn field(&mut self, out: &mut Wire, field: &FieldTy) -> Result<()> {
        use FieldTy::*;
        match field {
            Seq(e)
            | Columns(e)
            | Array(e, _)
            | View(e)
            | FixedSpan(e)
            | SeqSpan(e)
            | IndexedSpan(e)
            | Locator(e)
            | Mut(e)
            | SealedBuilder(e) => {
                out.b(match field {
                    Seq(_) => 4,
                    Columns(_) => 5,
                    Array(..) => 9,
                    View(_) => 13,
                    FixedSpan(_) => 17,
                    SeqSpan(_) => 18,
                    IndexedSpan(_) => 19,
                    Locator(_) => 21,
                    Mut(_) => 30,
                    SealedBuilder(_) => 32,
                    _ => unreachable!("the outer match selected a field with one nested element"),
                });
                out.u(self.leaf(e));
                if let Array(_, n) = field {
                    out.w(*n);
                }
            }
            Map(k, v) => {
                out.b(15);
                out.u(self.leaf(k));
                out.u(self.leaf(v));
            }
            Ptr(pt) | BorrowMut(pt) => {
                out.b(if matches!(field, Ptr(_)) { 27 } else { 31 });
                out.u(self.pointer(*pt)?);
            }
            Scalar(_) | Vector(_) | Inline(_) | Box(_) | Rc(_) | Arc(_) | RegionRef(_) | Fn(_)
            | OwnFn(_) | ScopedFn(_) | Handle(_) | Text | Link(_) | FrozenBytes | Shared(_)
            | Dest | Writer | Code(_) | Descriptor(_) | CodeSlot(_) => out.operand(field)?,
        }
        Ok(())
    }

    fn synthetic(&mut self, out: &mut Wire, repr: u8, ty: &FieldTy) -> Result<()> {
        use FieldTy::*;
        let (size, align, logical) = match ty {
            Text | FixedSpan(_) | SeqSpan(_) | IndexedSpan(_) | Link(_) => (0, 1, 0),
            Inline(t) if matches!(self.m.types[t.index()].repr, Repr::Compact(_)) => (0, 1, 0),
            _ => layout::held_size(&self.m.types, self.recipes, Repr::Scoped, ty),
        };
        out.header(size, size, logical, align, repr);
        out.b(0);
        out.u(1);
        out.u(1);
        out.w(0);
        self.field(out, ty)?;
        out.b(0);
        Ok(())
    }

    fn pointee(&mut self, out: &mut Wire, pt: &Pointee) -> Result<()> {
        use FieldTy::*;
        use Pointee as P;
        let (repr, ty) = match pt {
            P::Place(PlaceTy::Declared(t)) => (7, Inline(TypeRef(t.0))),
            P::Place(PlaceTy::Value(Ty::Scalar(s))) => (7, Scalar(*s)),
            P::Place(PlaceTy::Value(Ty::Vector(v))) => (7, Vector(*v)),
            P::Place(PlaceTy::Value(Ty::Ptr(p))) => (7, Ptr(*p)),
            P::Node(ty) => (8, ty.clone()),
            P::Storage(ty) => (9, ty.clone()),
            P::Env(t) => (10, Inline(TypeRef(t.0))),
            P::Static(d) => {
                let field = match &self.m.statics[d.index()] {
                    Static::Bytes { bytes, .. } => Array(
                        std::boxed::Box::new(Scalar(layout::Scalar::U8)),
                        bytes.len() as u64,
                    ),
                    Static::Aggregate { ty, .. } => Inline(TypeRef(ty.0)),
                    _ => return Err("Static.Unbound".into()),
                };
                (11, field)
            }
            P::Function(s) => (12, Fn(SigRef(s.0))),
            P::Descriptor(s) => (13, Descriptor(SigRef(s.0))),
            P::Pack(s) => (14, Code(SigRef(s.0))),
            P::PackSlot(s) => (15, CodeSlot(SigRef(s.0))),
            P::PackEntry(_) => return Err("Layout.PackEntry".into()),
            P::Writer(ty) => (16, ty.clone()),
            P::Token(token) => match token {
                TokenKind::Handle(h) => (17, Handle(*h)),
                TokenKind::Writer => (18, Writer),
                TokenKind::Dest => (19, Dest),
                TokenKind::Region => (20, Scalar(layout::Scalar::U64)),
                TokenKind::RegionEntry => (21, Scalar(layout::Scalar::U64)),
                TokenKind::Context => (22, Scalar(layout::Scalar::U64)),
                TokenKind::NoStorage => (23, Scalar(layout::Scalar::U64)),
                TokenKind::Env => (24, Scalar(layout::Scalar::U64)),
            },
        };
        self.synthetic(out, repr, &ty)
    }

    pub(super) fn layouts(&mut self) -> Result<Wire> {
        let mut out = Wire::default();
        out.u(0);
        for (shape, recipe) in self.m.types[..self.types].iter().zip(self.recipes) {
            let fields = |i: usize| match &shape.body {
                layout::Body::Record(fields) => fields.as_slice(),
                layout::Body::Variant(cases) => cases[i].fields.as_slice(),
            };
            match &recipe.layout {
                Layout::Fixed(fixed) => {
                    let repr = match shape.repr {
                        Repr::Own => 0,
                        Repr::Resource => 1,
                        Repr::Region => 2,
                        Repr::Scoped => 4,
                        Repr::Compact(_) => return Err("Layout.Repr".into()),
                    };
                    let (held, logical) = match shape.repr {
                        Repr::Resource => (8, 8),
                        Repr::Region => (8, 16),
                        _ => (fixed.size, recipe.logical_size.ok_or("Layout.Size")?),
                    };
                    out.header(fixed.size, held, logical, fixed.align, repr);
                    out.tag(fixed.tag);
                    out.count(fixed.offsets.len())?;
                    for (i, offsets) in fixed.offsets.iter().enumerate() {
                        out.count(offsets.len())?;
                        for (&offset, field) in offsets.iter().zip(fields(i)) {
                            out.w(offset);
                            self.field(&mut out, &field.ty)?;
                        }
                    }
                }
                Layout::Compact(set) => {
                    let repr = [3, 5, 6][set.declared.index()];
                    out.header(0, 0, 0, 1, repr);
                    // The live holder selects a recipe, including for nested
                    // projections whose declaration has another default width.
                    for recipe in &set.at {
                        out.operand(&recipe.fixed_extent)?;
                        out.tag(recipe.tag);
                        out.count(recipe.fields.len())?;
                        for (i, positions) in recipe.fields.iter().enumerate() {
                            out.count(positions.len())?;
                            for (position, field) in positions.iter().zip(fields(i)) {
                                out.operand(position)?;
                                self.field(&mut out, &field.ty)?;
                            }
                        }
                    }
                }
            }
            out.option(
                shape
                    .finalizer
                    .map(|f| {
                        self.local
                            .get(&FuncId(f.0))
                            .copied()
                            .ok_or("Layout.Finalizer")
                    })
                    .transpose()?,
            );
        }
        for pt in &self.m.pointees[..self.pointers] {
            self.pointee(&mut out, pt)?;
        }
        let mut i = 0;
        while i < self.leaves.len() {
            self.synthetic(&mut out, 7, &self.leaves[i].clone())?;
            i += 1;
        }
        let count = u32::try_from(self.types + self.pointers + i).map_err(|_| "Layout.Count")?;
        out.0[..4].copy_from_slice(&count.to_le_bytes());
        Ok(out)
    }
}

impl Wire {
    fn header(&mut self, size: u64, held: u64, logical: u64, align: u64, repr: u8) {
        self.w(size);
        self.w(held);
        self.w(logical);
        self.w(align);
        self.b(repr);
    }
    fn tag(&mut self, tag: Option<Tag>) {
        self.b(u8::from(tag.is_some()));
        if let Some(tag) = tag {
            self.w(tag.offset);
            self.b(tag.width as u8);
            match tag.encoding {
                Encoding::Direct => self.b(0),
                Encoding::Niche {
                    dataful,
                    first,
                    last,
                    start,
                } => {
                    self.b(1);
                    self.u(dataful);
                    self.u(first);
                    self.u(last);
                    self.w(start);
                }
            }
        }
    }
}
