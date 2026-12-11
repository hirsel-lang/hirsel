use super::*;

pub(super) fn inline_deps(shape: &Shape) -> impl Iterator<Item = TypeRef> + '_ {
    shape_fields(shape)
        .flat_map(|f| match &f.ty {
            FieldTy::Mut(carrier) => match &**carrier {
                FieldTy::Map(k, v) => [inline_target(k), inline_target(v)],
                FieldTy::Seq(e) | FieldTy::Columns(e) => [inline_target(e), None],
                _ => [None, None],
            },
            field => [inline_target(field), None],
        })
        .flatten()
}

pub(super) fn shape_fields(shape: &Shape) -> impl Iterator<Item = &Field> {
    let (fields, cases): (&[Field], &[_]) = match &shape.body {
        Body::Record(f) => (f, &[]),
        Body::Variant(c) => (&[], c),
    };
    fields
        .iter()
        .chain(cases.iter().flat_map(|c| c.fields.iter()))
}

fn inline_target(ty: &FieldTy) -> Option<TypeRef> {
    match ty {
        FieldTy::Inline(t) => Some(*t),
        FieldTy::Array(e, _) => inline_target(e),
        FieldTy::FixedSpan(e) | FieldTy::View(e) | FieldTy::Mut(e) => inline_target(e),
        _ => None,
    }
}
