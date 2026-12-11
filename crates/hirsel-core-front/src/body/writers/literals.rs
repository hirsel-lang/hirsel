use super::*;

impl<'c, 'a> Cx<'c, 'a, '_> {
    /// A writer argument carries the frame pointer directly or borrows its slot.
    pub(super) fn read_writer(&mut self, place: ValueId, n: NodeId) -> ValueId {
        let frame_ty = self.writer_frame_ptr();
        if self.b.values[place.index()] == frame_ty {
            return place;
        }
        let at = self.address(AddressBase::Value(place), &[], PlaceTy::Value(frame_ty), n);
        self.read_bits(at, frame_ty, n)
    }

    /// `emit(f)` is a nested writer form, not a call with a missing writer operand.
    pub(super) fn emit_callback(&self, a: NodeId) -> Option<(usize, NodeId, NodeId)> {
        if self.kind(a) != NodeKind::Call {
            return None;
        }
        let &[head, callback] = self.kids(a) else {
            return None;
        };
        let f = self.named_callee(head)?;
        self.is_emit(f).then_some((f, head, callback))
    }

    /// The case, fields and operands of the construction literal `a` of decl `d`.
    #[allow(clippy::type_complexity)]
    pub(super) fn literal_parts(
        &mut self,
        a: NodeId,
        d: DeclId,
    ) -> Option<(
        Option<u32>,
        &'c [crate::decls::FieldDecl],
        bool,
        &'c [NodeId],
    )> {
        let p: &'c Program<'a> = self.p;
        let (callee, args): (NodeId, &'c [NodeId]) = match self.kind(a) {
            NodeKind::Call => {
                let c: &'c [NodeId] = self.kids(a);
                (c[0], &c[1..])
            }
            NodeKind::Path => (a, &[]),
            _ => return None,
        };
        if self.kind(callee) != NodeKind::Path {
            return None;
        }
        let decl = &p.decls[d.index()];
        match p.target(self.at, callee)? {
            Target::ContextualConstructor { name, module } => {
                let source = &p.modules[self.at.module as usize];
                let from = source.id;
                let tests = p.index.is_test_source(source.source);
                if module.is_some()
                    && !p
                        .index
                        .constructor_candidates(from, *name, *module, tests)
                        .any(|id| p.by_definition[id.0 as usize] == Some(Def::Type(d)))
                {
                    return None;
                }
                self.out.constructor_types.insert(decl.path.clone());
                let text = p.index.symbols.text(*name);
                match &decl.body {
                    DeclBody::Variant(cs) => {
                        let i = cs.iter().position(|c| c.name == text)?;
                        Some((Some(i as u32), &cs[i].fields, cs[i].labelled, args))
                    }
                    DeclBody::Record(fs) if decl.path.0.name == text => {
                        Some((None, fs, true, args))
                    }
                    _ => None,
                }
            }
            Target::Definition(id) => match (p.by_definition[id.0 as usize].as_ref(), &decl.body) {
                (Some(Def::Type(x)), DeclBody::Record(fs)) if *x == d && !args.is_empty() => {
                    Some((None, fs, true, args))
                }
                _ => None,
            },
            _ => None,
        }
    }
}

impl<'c, 'a> Cx<'c, 'a, '_> {
    /// `text.copy_in(r, s)`: `{_, W = 8 @8, count @16, bytes @24}`, charged
    /// `round8(8 + len)` (MEM-24), located at 16.
    pub(super) fn copy_in(
        &mut self,
        region: ValueId,
        s: ValueId,
        result: TyId,
        n: NodeId,
    ) -> Option<ValueId> {
        let u64t = Ty::Scalar(Scalar::U64);
        let id = self.place_row(result, "a built-in result without a place is not built", n)?;
        let to = self.new_slot(PlaceTy::Declared(id), n);
        let len = self.get_word(AddressBase::Value(s), 8, u64t, n)?;
        let (block, available, charge, size) =
            self.region_blob(region, len, super::spans::ElemSize::Known(1), n)?;
        let blob_ty = self.e.byte_storage_ptr();
        let null = self.konst(blob_ty, 0, n)?;
        let admitted = self.test(CompareOp::Ne, block, null, n);
        self.raise_unless(admitted, charge, available, n);
        let blob_row = self.e.blob_carrier_row();
        let published = self.address(
            AddressBase::Address(to),
            &[Step::Field(0), Step::Field(0)],
            PlaceTy::Declared(blob_row),
            n,
        );
        let dst_blob = self.new_blob_buffer(n);
        self.inst(
            Inst::Carrier {
                to: dst_blob,
                kind: CarrierKind::Block {
                    block,
                    len: size,
                    capacity: size,
                },
            },
            n,
        );
        let w = self.u64k(8, n)?;
        self.blob_put_u64(dst_blob, 8, w, n)?;
        self.blob_put_u64(dst_blob, 16, len, n)?;
        let data = self.u64k(24, n)?;
        self.copy_string(dst_blob, data, s, len, n)?;
        let at = self.u64k(16, n)?;
        self.freeze_blob(published, dst_blob, n);
        let dst_at = self.address(
            AddressBase::Address(to),
            &[Step::Field(0), Step::Field(1)],
            PlaceTy::Value(u64t),
            n,
        );
        self.inst(
            Inst::Store {
                address: dst_at,
                value: at,
            },
            n,
        );
        Some(self.pointer(to, n))
    }
}
