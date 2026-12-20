use super::{AddressId, LayoutQuery, PlaceTy, TypeId, ValueId};
use hirsel_core_layout::{FieldTy, Layout, RecipeRow, Repr, Row, TypeRef};
use std::sync::Arc;

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, Eq, PartialEq, Hash)]
pub enum AllocKind {
    Own { edge: Arc<FieldTy> },
    Environment { ty: TypeRef },
    Region,
    Resource { grant: u64, ty: TypeRef },
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum AllocSize {
    Bytes(ValueId),
    Capacity(ValueId),
}

impl AllocSize {
    pub fn value(self) -> ValueId {
        match self {
            Self::Bytes(v) | Self::Capacity(v) => v,
        }
    }
}

impl AllocKind {
    pub fn own(edge: FieldTy) -> Self {
        Self::Own {
            edge: Arc::new(edge),
        }
    }
}

pub fn sequence_edge(shapes: &[Row], place: PlaceTy) -> Option<&FieldTy> {
    let PlaceTy::Declared(t) = place else {
        return None;
    };
    match &shapes.get(t.index())?.body {
        hirsel_core_layout::Body::Record(fields) => match fields.as_slice() {
            [f] if matches!(f.ty, FieldTy::Seq(_)) => Some(&f.ty),
            _ => None,
        },
        hirsel_core_layout::Body::Variant(_) => None,
    }
}

pub fn closed_edge(shapes: &[Row], place: PlaceTy) -> Option<&FieldTy> {
    let PlaceTy::Declared(t) = place else {
        return None;
    };
    match &shapes.get(t.index())?.body {
        hirsel_core_layout::Body::Record(fields) => match fields.as_slice() {
            [f] if matches!(
                f.ty,
                FieldTy::Seq(_) | FieldTy::Columns(_) | FieldTy::Map(..)
            ) =>
            {
                Some(&f.ty)
            }
            _ => None,
        },
        hirsel_core_layout::Body::Variant(_) => None,
    }
}

pub fn carrier_edge(shapes: &[Row], place: PlaceTy) -> Option<&FieldTy> {
    let PlaceTy::Declared(t) = place else {
        return None;
    };
    let hirsel_core_layout::Body::Record(fields) = &shapes.get(t.index())?.body else {
        return None;
    };
    let [f] = fields.as_slice() else {
        return None;
    };
    let mut ty = &f.ty;
    while let FieldTy::View(inner) | FieldTy::Mut(inner) = ty {
        ty = inner;
    }
    matches!(ty, FieldTy::Seq(_) | FieldTy::Columns(_) | FieldTy::Map(..)).then_some(ty)
}

pub fn byte_carrier(shapes: &[Row], carrier: TypeId) -> bool {
    matches!(
        sequence_edge(shapes, PlaceTy::Declared(carrier)),
        Some(FieldTy::Seq(element)) if **element == FieldTy::Scalar(hirsel_core_layout::Scalar::U8)
    )
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum AllocPlace {
    Current,
    Like(ValueId),
    Region(ValueId),
    LentFrame(AddressId),
    ByteHead,
    ByteTail(ValueId),
    FileBuffer,
    FilePartner(ValueId),
    /// A zero-sized receipt for an elided allocation's current-limit charge
    /// during computed-constant evaluation, with `available` 0. Other runs
    /// return a non-null placeholder with `available` 1: the body frees the
    /// result only when `available` is 0.
    ConstantCharge,
    PrivateBytes,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Counted {
    Rc,
    Arc,
}

impl LayoutQuery {
    pub fn map_refs(&mut self, map: &mut impl hirsel_core_layout::RefMap) {
        match self {
            Self::FieldSize(field) | Self::FrameCapacity(field) => field.map_refs(map),
            Self::HeldSize(ty) | Self::BlockSize { ty, .. } => ty.0 = map.ty(TypeRef(ty.0)).0,
            Self::Target => {}
        }
    }

    pub fn native(&self, shapes: &[Row], recipes: &[RecipeRow]) -> u64 {
        let physical = hirsel_core_layout::PhysicalLayout::Native64;
        let stride = |f: &FieldTy| physical.held_size(shapes, recipes, Repr::Own, f).0;
        match self {
            Self::FieldSize(field) => stride(field),
            Self::HeldSize(ty) if shapes[ty.index()].repr == hirsel_core_layout::Repr::Region => {
                physical.pointer_bytes()
            }
            Self::HeldSize(ty) => stride(&FieldTy::Inline(TypeRef(ty.0))),
            Self::BlockSize { ty, prefix } => {
                let Layout::Fixed(layout) = &recipes[ty.index()].layout else {
                    unreachable!("block size of a compact type");
                };
                let size = layout.size.saturating_add(*prefix);
                if *prefix == 0 {
                    size
                } else {
                    size.saturating_add(7) & !7
                }
            }
            Self::FrameCapacity(field) => {
                let stride = stride(field).max(1);
                let capacity = hirsel_core_layout::FRAME_LIST_BYTES / stride;
                if capacity >= 4 { capacity } else { 0 }
            }
            Self::Target => unreachable!("a targeted selection is retained before layout"),
        }
    }
}
