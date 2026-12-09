use super::*;
use hirsel_core_layout::{Carried, Field, FuncRef, Repr, Shape, TypeRef};

#[test]
fn every_clone_walk_gaps_on_kernel_storage_and_finalizers() {
    let field = |name: &str, ty| Field {
        name: name.into(),
        ty,
    };
    let row = |name: &str, fields, finalizer| {
        hirsel_core_layout::Row::new(Shape {
            presentation: Default::default(),
            name: name.into(),
            repr: Repr::Own,
            carried: Carried::Address,
            body: ShapeBody::Record(fields),
            finalizer,
            clone: None,
            codec: None,
            key_codec: None,
            grant: 0,
            send: false,
            held: None,
        })
    };
    let mut base = Module::default();
    base.types = vec![
        row(
            "Plain",
            vec![field("x", FieldTy::Scalar(Scalar::U64))],
            None,
        ),
        row(
            "core@1/list/Slots[u64]",
            vec![field(
                "raw",
                FieldTy::Seq(Box::new(FieldTy::Scalar(Scalar::U64))),
            )],
            None,
        ),
        row(
            "RecursiveWrapper",
            vec![
                field("self", FieldTy::Box(TypeRef(2))),
                field(
                    "values",
                    FieldTy::Seq(Box::new(FieldTy::Inline(TypeRef(1)))),
                ),
            ],
            None,
        ),
        row(
            "core@1/test/Guard",
            vec![field("x", FieldTy::Scalar(Scalar::U64))],
            Some(FuncRef(0)),
        ),
        row(
            "OrdinaryList",
            vec![field(
                "raw",
                FieldTy::Seq(Box::new(FieldTy::Inline(TypeRef(0)))),
            )],
            None,
        ),
    ];
    for ty in [1, 2, 3] {
        let error = super::super::key_glue::ensure(&mut base.clone(), TypeId(ty), KeyOp::Clone)
            .unwrap_err();
        assert_eq!(
            error,
            "core-declared clone bodies for slot storage and core finalizers are not built"
        );
    }
    super::super::key_glue::ensure(&mut base, TypeId(4), KeyOp::Clone).unwrap();
}

/// A clone that fails after copying a carrier of holder words drops each
/// copied element by taking its holder word (OWN §2.1): the `free` or
/// `release` gives up the block's owner. Taken through a pointer to the
/// element, the word is a bare pointer that owns nothing (`ForgedOwner`).
#[test]
fn clone_cleanup_takes_each_holder_element_as_its_owner() {
    let row = |name: &str, fields: Vec<(&str, FieldTy)>| {
        hirsel_core_layout::Row::new(Shape {
            presentation: Default::default(),
            name: name.into(),
            repr: Repr::Own,
            carried: Carried::Address,
            body: ShapeBody::Record(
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
    };
    let item = TypeRef(0);
    for holder in [
        FieldTy::Box(item),
        FieldTy::Rc(item),
        FieldTy::Arc(item),
        FieldTy::Shared(item),
    ] {
        let mut m = Module::default();
        m.types = vec![
            row("Item", vec![("x", FieldTy::Scalar(Scalar::U64))]),
            // The second carrier's allocation may fail after the first is copied.
            row(
                "Held",
                vec![
                    ("held", FieldTy::Seq(Box::new(holder.clone()))),
                    ("more", FieldTy::Seq(Box::new(FieldTy::Scalar(Scalar::U64)))),
                ],
            ),
        ];
        super::super::key_glue::ensure(&mut m, TypeId(1), KeyOp::Clone).unwrap();
        hirsel_core_ir::wf::module(&m)
            .unwrap_or_else(|e| panic!("{holder:?}: {e}\n{}", hirsel_core_ir::text::print(&m)));
    }
}
