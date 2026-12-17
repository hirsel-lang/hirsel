//! The closed component's private per-call frame, its physical allocation
//! rule, its stack budget and the static bound on its cleanup drain. Both
//! backends lower a ClosedComponent against this one contract.
//!
//! The frame is the compiled code's context: the pinned register points at
//! it, so the ordinary stack check reads the limit at `STACK_LIMIT`.
//!
//! ```text
//! +0    provider state
//! +8    sticky failure status
//! +16   NativeReturn pointer
//! +24   checked stack limit
//! +32   committed validator steps
//! +40   reserved, zero
//! ```
//!
//! A buffer release drains on its own stack: a worklist (the kernel's
//! `WORKLIST_*` words, then the staged buffer's charge, payload and recipe)
//! and `depth` suspended slots, so a release nested in a recipe has its own.

pub mod release_zstd;

use crate::abi_layout::CONTEXT_STACK_LIMIT;
use crate::{Cleanup, FieldTy, Handle, RecipeRow, Repr, Row, TypeRef, cleanup_class};

/// Every component allocation is 8-aligned; the providers see no other value.
pub const ALIGN: u64 = 8;

pub const STATE: u64 = 0;
pub const STATUS: u64 = 8;
pub const RETURN: u64 = 16;
pub const STACK_LIMIT: u64 = 24;
pub const STEPS: u64 = 32;
pub const FRAME_BYTES: u64 = 48;

/// The checked limit sits this far below the entry's stack pointer.
pub const STACK_BUDGET: u64 = 512 << 10;
/// No native frame of the component may exceed this; the stack check runs
/// once its frame is made, so two frames can pass the limit.
pub const FRAME_CEILING: u64 = 64 << 10;
/// The providers' and the C intrinsics' stack below the deepest frame.
pub const HOST_CALLS: u64 = 64 << 10;
/// The stack the host must have below its call into the entry.
pub const STACK_ROOM: u64 = STACK_BUDGET + 2 * FRAME_CEILING + HOST_CALLS;

const _: () = assert!(STACK_LIMIT == CONTEXT_STACK_LIMIT as u64);

/// The staged buffer, past the kernel's worklist words.
pub const WORKLIST_CHARGE: u64 = 56;
pub const WORKLIST_PAYLOAD: u64 = 64;
pub const WORKLIST_RECIPE: u64 = 72;
pub const WORKLIST_BYTES: u64 = 80;

const _: () = assert!(WORKLIST_CHARGE == crate::abi_layout::WORKLIST_SITE_OWNER as u64 + 8);

/// One suspended buffer of the drain; it is freed with `ALIGN`.
pub const SLOT_BASE: u64 = 0;
pub const SLOT_PAYLOAD: u64 = 8;
pub const SLOT_RECIPE: u64 = 16;
pub const SLOT_CURSOR: u64 = 24;
pub const SLOT_SIZE: u64 = 32;
pub const SLOT_BYTES: u64 = 40;

/// The bytes a block occupies, and so the size its `alloc` and `free` both
/// name: its native extent, then any uncharged spare words after it rounds to
/// a word. `None` when that does not fit a `u64`.
pub fn extend(bytes: u64, spares: u64) -> Option<u64> {
    if spares == 0 {
        return Some(bytes);
    }
    bytes
        .checked_next_multiple_of(8)?
        .checked_add(spares.checked_mul(8)?)
}

/// A component's box stores its native payload followed by the same spare
/// continuation words as the allocation. It has no guest payer prefix.
pub fn box_bytes(shapes: &[Row], recipes: &[RecipeRow], ty: TypeRef) -> Option<u64> {
    let crate::Layout::Fixed(fixed) = &recipes[ty.index()].layout else {
        return None;
    };
    extend(
        fixed.size,
        crate::spare_words(shapes, recipes, &FieldTy::Box(ty)),
    )
}

/// Why a component's cleanup has no static drain bound.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Refusal {
    /// Dropping this type can reach another value of it.
    Cycle(TypeRef),
    /// Releasing this edge needs a runtime service (a count, a map, a
    /// finalizer, a resource) the component does not have.
    Edge(FieldTy),
}

#[derive(Clone, Copy)]
enum Seen {
    Todo,
    Active,
    Done(u64),
}

/// The drain depth of each cleanup edge: how many buffers are suspended at
/// once while releasing it, counting the buffer itself. A buffer whose
/// elements release nothing is freed in place and suspends nothing.
pub struct Depths<'a> {
    shapes: &'a [Row],
    recipes: &'a [RecipeRow],
    seen: Vec<Seen>,
}

impl<'a> Depths<'a> {
    pub fn new(shapes: &'a [Row], recipes: &'a [RecipeRow]) -> Self {
        Depths {
            shapes,
            recipes,
            seen: vec![Seen::Todo; shapes.len()],
        }
    }

    pub fn edge(&mut self, ty: &FieldTy) -> Result<u64, Refusal> {
        match ty {
            FieldTy::Inline(t) if matches!(self.shapes[t.index()].repr, Repr::Compact(_)) => Ok(0),
            FieldTy::Inline(t) => self.of(*t),
            FieldTy::Array(_, 0) => Ok(0),
            FieldTy::Array(e, _) => self.edge(e),
            FieldTy::Seq(e) | FieldTy::Columns(e) => {
                match cleanup_class(self.shapes, self.recipes, ty) {
                    Some(Cleanup::Terminal) => Ok(0),
                    _ => Ok(1 + self.edge(e)?),
                }
            }
            FieldTy::Box(_)
                if cleanup_class(self.shapes, self.recipes, ty) == Some(Cleanup::Terminal) =>
            {
                Ok(0)
            }
            FieldTy::Handle(Handle::Capability) => Ok(0),
            FieldTy::Box(_)
            | FieldTy::Rc(_)
            | FieldTy::Arc(_)
            | FieldTy::Shared(_)
            | FieldTy::Map(..)
            | FieldTy::OwnFn(_)
            | FieldTy::Code(_)
            | FieldTy::CodeSlot(_)
            | FieldTy::Handle(_) => Err(Refusal::Edge(ty.clone())),
            _ => Ok(0),
        }
    }

    pub fn of(&mut self, t: TypeRef) -> Result<u64, Refusal> {
        match self.seen[t.index()] {
            Seen::Done(d) => return Ok(d),
            Seen::Active => return Err(Refusal::Cycle(t)),
            Seen::Todo => {}
        }
        let recipes = self.recipes;
        let Some(drop) = &recipes[t.index()].drop else {
            self.seen[t.index()] = Seen::Done(0);
            return Ok(0);
        };
        if drop.finalizer.is_some() || self.shapes[t.index()].repr == Repr::Resource {
            return Err(Refusal::Edge(FieldTy::Inline(t)));
        }
        self.seen[t.index()] = Seen::Active;
        let mut depth = 0;
        for field in drop.fields.iter().flatten() {
            depth = depth.max(self.edge(&field.ty)?);
        }
        self.seen[t.index()] = Seen::Done(depth);
        Ok(depth)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Body, Carried, Field, Scalar, Shape, compute};

    fn record(name: &str, fields: Vec<(&str, FieldTy)>) -> Row {
        Row::new(Shape {
            presentation: Default::default(),
            name: name.into(),
            repr: Repr::Own,
            carried: Carried::Address,
            body: Body::Record(
                fields
                    .into_iter()
                    .map(|(name, ty)| Field {
                        name: name.into(),
                        ty,
                    })
                    .collect(),
            ),
            finalizer: None,
            clone: None,
            codec: None,
            key_codec: None,
            grant: 0,
            send: false,
            held: None,
        })
    }

    fn seq(e: FieldTy) -> FieldTy {
        FieldTy::Seq(Box::new(e))
    }

    /// The drain suspends one slot per buffer of releasing elements on the
    /// deepest path, and refuses any owning cycle or counted edge; a wrong
    /// bound overruns the drain's slots at run time.
    #[test]
    fn the_drain_depth_counts_suspended_buffers_and_refuses_cycles() {
        let bytes = FieldTy::FrozenBytes;
        let shapes = vec![
            record("Leaf", vec![("b", bytes.clone())]),
            record(
                "Doc",
                vec![
                    ("raw", seq(FieldTy::Scalar(Scalar::U8))),
                    ("leaves", seq(FieldTy::Inline(TypeRef(0)))),
                    ("tags", seq(seq(bytes.clone()))),
                ],
            ),
            record("Node", vec![("kids", seq(FieldTy::Inline(TypeRef(2))))]),
            record("Counted", vec![("shared", FieldTy::Rc(TypeRef(0)))]),
            record("Plain", vec![("n", FieldTy::Scalar(Scalar::U64))]),
            record("Docs", vec![("docs", seq(FieldTy::Inline(TypeRef(1))))]),
        ];
        let recipes = compute(&shapes).unwrap();
        let mut d = Depths::new(&shapes, &recipes);
        assert_eq!(d.edge(&seq(FieldTy::Scalar(Scalar::U8))), Ok(0));
        assert_eq!(d.edge(&seq(FieldTy::Inline(TypeRef(4)))), Ok(0));
        assert_eq!(d.edge(&seq(bytes.clone())), Ok(1));
        assert_eq!(d.edge(&seq(FieldTy::Inline(TypeRef(0)))), Ok(1));
        assert_eq!(d.of(TypeRef(1)), Ok(2));
        assert_eq!(d.of(TypeRef(5)), Ok(3));
        assert_eq!(d.of(TypeRef(2)), Err(Refusal::Cycle(TypeRef(2))));
        assert_eq!(
            d.of(TypeRef(3)),
            Err(Refusal::Edge(FieldTy::Rc(TypeRef(0))))
        );
    }

    #[test]
    fn retained_codec_rejects_views_inside_owned_buffers() {
        let byte = FieldTy::Scalar(Scalar::U8);
        let mut shapes = vec![
            record("Codec", vec![("chunks", seq(FieldTy::Inline(TypeRef(1))))]),
            record("Chunk", vec![("bytes", seq(byte.clone()))]),
        ];
        assert!(release_zstd::owns_storage(&shapes, TypeRef(0)));
        shapes[1] = record("Chunk", vec![("bytes", FieldTy::View(Box::new(seq(byte))))]);
        assert!(!release_zstd::owns_storage(&shapes, TypeRef(0)));
    }

    /// A block's size must not wrap: a wrapped extent hands `alloc` and
    /// `free` a tiny size for a large block.
    #[test]
    fn spare_words_follow_the_rounded_extent_without_wrapping() {
        assert_eq!(extend(5, 0), Some(5));
        assert_eq!(extend(5, 2), Some(24));
        assert_eq!(extend(16, 1), Some(24));
        assert_eq!(extend(u64::MAX - 3, 1), None);
        assert_eq!(extend(8, u64::MAX / 4), None);
    }
}
