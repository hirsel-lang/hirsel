use super::*;

pub(in crate::body) fn blob_carrier_row_in(module: &mut Module) -> TypeId {
    blob_row_in(module, crate::layout::Blob::View)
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
