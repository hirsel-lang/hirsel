use super::*;

pub(in crate::body) fn blob_carrier_row_in(module: &mut Module) -> TypeId {
    blob_row_in(module, crate::layout::Blob::View)
}

pub(super) fn clone_or_encode_signature(
    module: &mut Module,
    is_clone: bool,
    mut params: Vec<Param>,
    ty: TypeId,
) -> Signature {
    if is_clone {
        params.push(Param::Address {
            place: scalar_abi::mut_place(&module.types, ty),
            loan: Loan::Mut,
        });
        return Signature {
            params,
            results: vec![],
            dest: None,
            never: false,
            anchors: vec![Kept {
                into: Held::Param(1),
                from: hirsel_core_ir::KeptFrom::RegionOf(0),
                fields: vec![],
            }],
        };
    }
    let blob_row = blob_row_in(module, crate::layout::Blob::Buffer);
    params.extend([
        Param::Address {
            place: PlaceTy::Declared(blob_row),
            loan: Loan::Mut,
        },
        Param::Value(Ty::Scalar(Scalar::U64)),
    ]);
    Signature::new(params, vec![], None)
}

pub(super) fn blob_row_in(module: &mut Module, kind: crate::layout::Blob) -> TypeId {
    let name = kind.name();
    if let Some(i) = module.types.iter().position(|shape| shape.name == name) {
        return TypeId(i as u32);
    }
    let id = TypeId(module.types.len() as u32);
    module
        .types
        .push(hirsel_core_layout::Row::new(hirsel_core_layout::Shape {
            presentation: Default::default(),
            name: name.into(),
            repr: LRepr::Scoped,
            carried: Carried::Address,
            body: ShapeBody::Record(vec![hirsel_core_layout::Field {
                name: "data".into(),
                ty: kind.field(),
            }]),
            finalizer: None,
            clone: None,
            codec: None,
            key_codec: None,
            grant: 0,
            send: false,
            held: None,
        }));
    id
}

impl Derive<'_> {
    pub(super) fn locator_window(
        &mut self,
        code: &mut Code,
        from: AddressId,
    ) -> Result<(AddressId, ValueId, ValueId), &'static str> {
        let row = blob_carrier_row_in(self.module);
        if self.recipes.len() < self.module.types.len() {
            hirsel_core_layout::extend(&self.module.types, &mut self.recipes)
                .map_err(|_| "blob carrier recipe is not built")?;
        }
        let place = PlaceTy::Declared(row);
        let slot = SlotId(code.body.slots.len() as u32);
        code.body.slots.push(place);
        code.inst(Inst::StorageLive { slot });
        let blob = code.addr_at(AddressBase::Slot(slot), &[], place);
        code.inst(Inst::Carrier {
            to: blob,
            kind: CarrierKind::LocatorWindow { from },
        });
        let at = code.value(Ty::Scalar(Scalar::U64));
        let width = code.value(Ty::Scalar(Scalar::U64));
        for (result, mode) in [(at, ReadMode::LocatorAt), (width, ReadMode::LocatorWidth)] {
            code.inst(Inst::Read {
                result,
                address: from,
                mode,
            });
        }
        Ok((blob, at, width))
    }
}
