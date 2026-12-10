use super::*;

/// A view is a distinct generic argument. Its holder borrows the target's
/// field representation, while a parameter passes the target's own bytes.
pub(crate) fn view_row(shapes: &mut Vec<Row>, names: &mut ShapeNames, target: TypeRef) -> TypeRef {
    let source = &shapes[target.index()];
    let name = format!("View[{}]", source.name);
    if let Some(&row) = names.get(&name) {
        return row;
    }
    let field = source.held.clone().unwrap_or(FieldTy::Inline(target));
    let shape = Shape {
        name,
        repr: LRepr::Scoped,
        carried: source.carried,
        presentation: hirsel_core_layout::show::Presentation {
            value: source.presentation.value.clone(),
            fields: vec![],
        },
        body: record(vec![("value", view_field(FieldTy::Inline(target)))]),
        held: Some(view_field(field)),
        finalizer: None,
        clone: None,
        codec: None,
        key_codec: None,
        grant: 0,
        send: false,
    };
    intern_shape(shapes, names, shape).0
}

pub(crate) fn view_target(shape: &Shape) -> Option<TypeRef> {
    if !matches!(shape.held, Some(FieldTy::View(_))) {
        return None;
    }
    let [field] = shape.fields(None)? else {
        return None;
    };
    let FieldTy::View(inner) = &field.ty else {
        return None;
    };
    let FieldTy::Inline(target) = **inner else {
        return None;
    };
    Some(target)
}

/// The field holding a view of a value held as `inner`: its bytes again when `inner`
/// already is a view.
pub(crate) fn view_field(inner: FieldTy) -> FieldTy {
    match inner {
        FieldTy::View(_) => inner,
        _ => FieldTy::View(Box::new(inner)),
    }
}

pub(crate) fn blob_carrier_row(shapes: &mut Vec<Row>, names: &mut ShapeNames) -> TypeId {
    scoped_slot_row(shapes, names, "core@1/core/$blob_carrier", || {
        (
            "data",
            FieldTy::View(Box::new(FieldTy::Seq(Box::new(FieldTy::Scalar(
                Scalar::U8,
            ))))),
        )
    })
}

pub(crate) fn region_alias_row(shapes: &mut Vec<Row>, names: &mut ShapeNames, pt: PtId) -> TypeId {
    scoped_slot_row(shapes, names, "core@1/core/$region_alias", || {
        ("region", FieldTy::Ptr(pt))
    })
}

fn scoped_slot_row(
    shapes: &mut Vec<Row>,
    of: &mut ShapeNames,
    name: &str,
    field: impl FnOnce() -> (&'static str, FieldTy),
) -> TypeId {
    if let Some(&r) = of.get(name) {
        return TypeId(r.0);
    }
    let (row, _) = intern_shape(
        shapes,
        of,
        Shape {
            presentation: Default::default(),
            name: name.into(),
            repr: LRepr::Scoped,
            carried: Carried::Address,
            body: record(vec![field()]),
            finalizer: None,
            clone: None,
            codec: None,
            key_codec: None,
            grant: 0,
            send: false,
            held: None,
        },
    );
    TypeId(row.0)
}
