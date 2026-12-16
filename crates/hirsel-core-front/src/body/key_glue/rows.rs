use super::*;
pub(in crate::body) fn hash_state_row(module: &mut Module) -> TypeId {
    const NAME: &str = "core@1/map/$hash_state";
    if let Some(i) = module.types.iter().position(|shape| shape.name == NAME) {
        return TypeId(i as u32);
    }
    let state = TypeId(module.types.len() as u32);
    module
        .types
        .push(hirsel_core_layout::Row::new(hirsel_core_layout::Shape {
            presentation: Default::default(),
            name: NAME.into(),
            repr: LRepr::Scoped,
            carried: Carried::Address,
            body: ShapeBody::Record(vec![hirsel_core_layout::Field {
                name: "words".into(),
                ty: FieldTy::Array(
                    Box::new(FieldTy::Scalar(Scalar::U64)),
                    hirsel_core_layout::map_hash::STATE_WORDS as u64,
                ),
            }]),
            finalizer: None,
            clone: None,
            codec: None,
            key_codec: None,
            grant: 0,
            send: false,
            held: None,
        }));
    state
}

pub(in crate::body) fn seq_wrapper_row(
    module: &mut Module,
    recipes: &mut Vec<RecipeRow>,
    field: &FieldTy,
) -> Result<TypeId, &'static str> {
    if let Some(i) = module.types.iter().position(|r| {
        r.repr == LRepr::Scoped
            && r.name.starts_with("$glue_seq_wrap_")
            && matches!(&r.body, ShapeBody::Record(fs) if fs.len() == 1 && fs[0].ty == *field)
    }) {
        return Ok(TypeId(i as u32));
    }
    let id = TypeId(module.types.len() as u32);
    module
        .types
        .push(hirsel_core_layout::Row::new(hirsel_core_layout::Shape {
            presentation: Default::default(),
            name: format!("$glue_seq_wrap_{}", id.0),
            repr: LRepr::Scoped,
            carried: Carried::Address,
            body: ShapeBody::Record(vec![hirsel_core_layout::Field {
                name: "v".into(),
                ty: field.clone(),
            }]),
            finalizer: None,
            clone: None,
            codec: None,
            key_codec: None,
            grant: 0,
            send: false,
            held: None,
        }));
    hirsel_core_layout::extend(&module.types, recipes)
        .map_err(|_| "glue sequence wrapper layout is not built")?;
    Ok(id)
}
