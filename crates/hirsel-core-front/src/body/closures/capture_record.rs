use super::*;

impl<'c, 'a> Cx<'c, 'a, '_> {
    pub(super) fn check_capture(&mut self, original: Var, owning: bool, n: NodeId) {
        if self.guest_borrow(original.ty) {
            self.refuse("FFI-12", n, "guest memory cannot be captured");
        } else if matches!(self.t.kind(original.ty),TyKind::Adt(d,_) if self.p.decls[d.index()].role==Some(Role::Writer))
        {
            self.refuse("MEM-4", n, "a Writer is never captured");
        } else if owning {
            if self.capture_holds(original.ty)
                & (crate::decls::H_OTHER_RESOURCE
                    | crate::H_CAPABILITY
                    | crate::H_SCOPED
                    | crate::H_REGION)
                != 0
            {
                self.refuse(
                    "LANG-14",
                    n,
                    "an owning closure capture holds a resource other than Latest, Sender or Receiver, a capability, a scoped value or a region reference",
                );
            } else if !self.copies(original.ty)
                && matches!(
                    original.origin,
                    Origin::ViewParam | Origin::MutParam | Origin::PatternView
                )
            {
                self.refuse(
                    "LANG-14",
                    n,
                    "an owning closure cannot move a borrowed capture",
                );
            }
        }
    }

    pub(super) fn close_capture_record(&mut self, n: NodeId) -> Option<TypeId> {
        let frame = self.capture_frame.as_ref()?;
        if frame.owning {
            if frame.captures.is_empty() {
                return None;
            }
            let base = frame.own_record;
            let types = frame
                .captures
                .iter()
                .map(|capture| frame.outer[capture.slot as usize].unwrap().ty)
                .collect();
            let record = self.t.mk(TyKind::Tuple(types));
            let row = self.place_row(
                record,
                "a closure environment without a place is not built",
                n,
            )?;
            if let Some(base) = base {
                self.b.addresses[base.index()].ty = PlaceTy::Declared(row);
            }
            let env_ty = self.e.env_ptr(row);
            self.patch_closure_env_ty(env_ty);
            Some(row)
        } else {
            if frame.scoped_fields.is_empty() {
                return None;
            }
            let fields: Vec<_> = frame
                .scoped_fields
                .iter()
                .enumerate()
                .map(|(i, ty)| hirsel_core_layout::Field {
                    name: format!("c{i}"),
                    ty: ty.clone(),
                })
                .collect();
            let row = TypeId(self.e.module.types.len() as u32);
            self.e
                .module
                .types
                .push(std::sync::Arc::new(hirsel_core_layout::Shape {
                    name: format!("$scoped_env_{}", row.0),
                    repr: hirsel_core_layout::Repr::Scoped,
                    body: hirsel_core_layout::Body::Record(fields),
                    finalizer: None,
                    clone: None,
                    codec: None,
                    key_codec: None,
                    grant: 0,
                    send: false,
                    carried: hirsel_core_layout::Carried::Address,
                    held: None,
                    presentation: Default::default(),
                }));
            let env_ty = self.e.decl_ptr(row);
            self.patch_closure_env_ty(env_ty);
            Some(row)
        }
    }
}

impl Cx<'_, '_, '_> {
    pub(in crate::body) fn replace_descriptor_component(
        &mut self,
        result: ValueId,
        component: anchors::Component,
        value: Option<ValueId>,
    ) {
        let old = self.descriptors.of(Some(result));
        let new = self.descriptors.of(value);
        match self.descriptors.replace(old, &[component], new) {
            Some(id) => {
                self.descriptors.values.insert(result, id);
            }
            None => {
                self.descriptors.values.remove(&result);
            }
        }
    }
}
