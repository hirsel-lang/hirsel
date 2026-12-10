//! Fixed-size and plain-byte layout helpers for `wf::facts`.

use super::*;

pub(super) fn place_fixed_size(m: &Module, recipes: &[RecipeRow], p: PlaceTy) -> Option<u64> {
    match p {
        PlaceTy::Value(Ty::Scalar(s)) => Some(s.size()),
        PlaceTy::Value(Ty::Ptr(_)) => Some(8),
        PlaceTy::Value(Ty::Vector(v)) => Some(v.size()),
        PlaceTy::Declared(t) => {
            if matches!(
                m.types.get(t.index()).map(|r| &r.repr),
                Some(Repr::Resource | Repr::Region)
            ) {
                Some(8)
            } else {
                match &recipes.get(t.index())?.layout {
                    Layout::Fixed(f) => Some(f.size),
                    Layout::Compact(_) => None,
                }
            }
        }
    }
}

pub(super) fn at_fixed_size(m: &Module, recipes: &[RecipeRow], at: &At) -> Option<u64> {
    match at {
        At::Value(v) => place_fixed_size(m, recipes, PlaceTy::Value(*v)),
        At::Declared(t) => place_fixed_size(m, recipes, PlaceTy::Declared(*t)),
        At::Array(e, n) => {
            let stride = hirsel_core_layout::field_size(&m.types, recipes, e).0;
            n.checked_mul(stride)
        }
        _ => None,
    }
}

/// Whether `[start, end)` inside fixed-size place `at` lies in bounds and covers
/// strictly plain bytes (no pointer, holder, carrier, handle, callable, or variant tag).
pub(super) fn plain_bytes_only(
    m: &Module,
    recipes: &[RecipeRow],
    at: &At,
    start: u64,
    end: u64,
) -> bool {
    if start > end {
        return false;
    }
    match at {
        At::Value(Ty::Scalar(s)) => end <= s.size(),
        At::Value(Ty::Vector(v)) => end <= v.size(),
        At::Value(Ty::Ptr(_))
        | At::Pointer(_)
        | At::Counted(_)
        | At::Node(_)
        | At::Env(_)
        | At::Field(_)
        | At::Static(_)
        | At::Descriptor(_)
        | At::Pack(_)
        | At::Storage(_)
        | At::StorageRegion { .. }
        | At::MapEntry(..) => false,
        At::Array(e, n) => {
            let stride = hirsel_core_layout::field_size(&m.types, recipes, e).0;
            let Some(total) = n.checked_mul(stride) else {
                return false;
            };
            if end > total {
                return false;
            }
            if start == end || stride == 0 {
                return true;
            }
            let elem_at = places::field_at(m, e);
            if plain_whole_no_tags(m, recipes, &elem_at) {
                return true;
            }
            let first = start / stride;
            let last = (end - 1) / stride;
            for idx in first..=last {
                let elem_start = idx * stride;
                let sub_s = start.saturating_sub(elem_start);
                let sub_e = (end - elem_start).min(stride);
                if !plain_bytes_only(m, recipes, &elem_at, sub_s, sub_e) {
                    return false;
                }
            }
            true
        }
        At::Declared(t) => {
            let Some(shape) = m.types.get(t.index()) else {
                return false;
            };
            if matches!(shape.repr, Repr::Resource | Repr::Region) {
                return false;
            }
            let Some(recipe) = recipes.get(t.index()) else {
                return false;
            };
            let Layout::Fixed(fixed) = &recipe.layout else {
                return false;
            };
            if end > fixed.size {
                return false;
            }
            if fixed.tag.is_some() {
                return false;
            }
            let RowBody::Record(fields) = &shape.body else {
                return false;
            };
            if recipe.plain && plain_whole_no_tags(m, recipes, at) {
                return true;
            }
            for (fi, f) in fields.iter().enumerate() {
                let f_off = fixed.offsets[0][fi];
                let f_size = hirsel_core_layout::field_size(&m.types, recipes, &f.ty).0;
                let f_end = f_off.saturating_add(f_size);
                if start < f_end && end > f_off {
                    let sub_s = start.saturating_sub(f_off);
                    let sub_e = (end - f_off).min(f_size);
                    let fat = places::field_at(m, &f.ty);
                    if !plain_bytes_only(m, recipes, &fat, sub_s, sub_e) {
                        return false;
                    }
                }
            }
            true
        }
    }
}

pub(super) fn plain_whole_no_tags(m: &Module, recipes: &[RecipeRow], at: &At) -> bool {
    match at {
        At::Value(Ty::Scalar(_) | Ty::Vector(_)) => true,
        At::Array(e, _) => plain_whole_no_tags(m, recipes, &places::field_at(m, e)),
        At::Declared(t) => {
            let Some(shape) = m.types.get(t.index()) else {
                return false;
            };
            if matches!(shape.repr, Repr::Resource | Repr::Region) {
                return false;
            }
            let Some(recipe) = recipes.get(t.index()) else {
                return false;
            };
            if !recipe.plain {
                return false;
            }
            let Layout::Fixed(fixed) = &recipe.layout else {
                return false;
            };
            if fixed.tag.is_some() {
                return false;
            }
            let RowBody::Record(fields) = &shape.body else {
                return false;
            };
            fields
                .iter()
                .all(|f| plain_whole_no_tags(m, recipes, &places::field_at(m, &f.ty)))
        }
        _ => false,
    }
}
