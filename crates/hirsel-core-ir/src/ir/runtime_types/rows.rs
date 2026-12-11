//! Row predicates the runtime-op typing asks of a declared row.

use crate::ir::{Module, PlaceTy, Scalar, Ty, TypeId};
use hirsel_core_layout::{Body as ShapeBody, FieldTy, Handle, Repr, TypeRef};

pub(crate) fn is_plain_field(module: &Module, field: &FieldTy, depth: usize) -> bool {
    if depth > 32 {
        return false;
    }
    match field {
        FieldTy::Scalar(_) | FieldTy::Vector(_) => true,
        FieldTy::Array(inner, _) => is_plain_field(module, inner, depth + 1),
        FieldTy::Inline(id) => is_plain_row(module, TypeId(id.0), depth + 1),
        _ => false,
    }
}

pub(crate) fn is_plain_row(module: &Module, id: TypeId, depth: usize) -> bool {
    if depth > 32 {
        return false;
    }
    let Some(shape) = module.types.get(id.index()) else {
        return false;
    };
    if !matches!(shape.repr, Repr::Own | Repr::Region | Repr::Scoped) {
        return false;
    }
    match &shape.body {
        ShapeBody::Record(fields) => fields
            .iter()
            .all(|f| is_plain_field(module, &f.ty, depth + 1)),
        ShapeBody::Variant(cases) => cases.iter().all(|c| {
            c.fields
                .iter()
                .all(|f| is_plain_field(module, &f.ty, depth + 1))
        }),
    }
}

pub(crate) fn is_plain_place(module: &Module, place: PlaceTy) -> bool {
    match place {
        PlaceTy::Value(Ty::Scalar(_) | Ty::Vector(_)) => true,
        PlaceTy::Value(Ty::Ptr(_)) => false,
        PlaceTy::Declared(id) => is_plain_row(module, id, 0),
    }
}

pub(super) fn plain_place_size(
    module: &Module,
    recipes: &[hirsel_core_layout::RecipeRow],
    place: PlaceTy,
) -> Option<u64> {
    match place {
        PlaceTy::Value(Ty::Scalar(s)) => Some(s.size()),
        PlaceTy::Value(Ty::Vector(v)) => Some(v.size()),
        PlaceTy::Value(Ty::Ptr(_)) => None,
        PlaceTy::Declared(id) => {
            if !is_plain_row(module, id, 0) {
                return None;
            }
            match &recipes.get(id.index())?.layout {
                hirsel_core_layout::Layout::Fixed(f) => Some(f.size),
                hirsel_core_layout::Layout::Compact(_) => None,
            }
        }
    }
}

pub(super) fn is_byte_carrier_row(module: &Module, mut id: TypeId) -> bool {
    for _ in 0..=module.types.len() {
        let Some(shape) = module.types.get(id.index()) else {
            return false;
        };
        let ShapeBody::Record(fields) = &shape.body else {
            return false;
        };
        let [f] = fields.as_slice() else {
            return false;
        };
        let mut ty = &f.ty;
        while let FieldTy::View(inner) | FieldTy::Mut(inner) = ty {
            ty = inner;
        }
        match ty {
            FieldTy::Seq(inner) if **inner == FieldTy::Scalar(Scalar::U8) => return true,
            FieldTy::Text | FieldTy::FrozenBytes => return true,
            FieldTy::Inline(inner) => id = TypeId(inner.0),
            _ => return false,
        }
    }
    false
}

pub(super) fn is_flow_record(module: &Module, id: TypeId) -> bool {
    let Some(shape) = module.types.get(id.index()) else {
        return false;
    };
    if shape.repr != Repr::Scoped {
        return false;
    }
    let ShapeBody::Record(fields) = &shape.body else {
        return false;
    };
    fields.iter().all(|f| {
        matches!(
            f.ty,
            FieldTy::Scalar(_) | FieldTy::Handle(Handle::Flow) | FieldTy::Ptr(_)
        )
    })
}

pub(super) fn is_static_strings_row(module: &Module, id: TypeId, depth: usize) -> bool {
    if depth > 32 {
        return false;
    }
    if is_byte_carrier_row(module, id) {
        return true;
    }
    let Some(shape) = module.types.get(id.index()) else {
        return false;
    };
    let ShapeBody::Record(fields) = &shape.body else {
        return false;
    };
    !fields.is_empty()
        && fields
            .iter()
            .all(|f| is_static_strings_field(module, &f.ty, depth + 1))
}

pub(super) fn is_static_strings_field(module: &Module, field: &FieldTy, depth: usize) -> bool {
    if depth > 32 {
        return false;
    }
    match field {
        FieldTy::Seq(inner) if **inner == FieldTy::Scalar(Scalar::U8) => true,
        FieldTy::Inline(id) => is_static_strings_row(module, TypeId(id.0), depth + 1),
        FieldTy::Array(inner, _) => is_static_strings_field(module, inner, depth + 1),
        _ => false,
    }
}

pub(super) fn is_cause_row(module: &Module, id: TypeId) -> bool {
    let Some(shape) = module.types.get(id.index()) else {
        return false;
    };
    matches!(shape.repr, Repr::Own | Repr::Scoped)
        && matches!(shape.body, ShapeBody::Variant(_) | ShapeBody::Record(_))
}

pub(super) fn latest_arc_target(module: &Module, arc_row: TypeId) -> Option<TypeRef> {
    let shape = module.types.get(arc_row.index())?;
    let ShapeBody::Record(fields) = &shape.body else {
        return None;
    };
    match fields.as_slice() {
        [f] => match f.ty {
            FieldTy::Arc(inner) => Some(inner),
            _ => None,
        },
        _ => None,
    }
}
