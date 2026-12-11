use std::cell::{Cell, RefCell};

use hirsel_core_layout::{Carried, Case, Repr, Row, Shape, TypeRef, compute};

use super::*;

#[derive(Default)]
struct TestRegion {
    admissions: RefCell<Vec<(u64, u64, bool)>>,
    writes: RefCell<Vec<(u64, Vec<u8>)>>,
    refunds: RefCell<Vec<(u64, u64)>>,
    freezes: Cell<u32>,
    interrupt: Cell<bool>,
}

struct Frozen(Vec<u8>);

impl Region for TestRegion {
    type Block = Vec<u8>;
    type Frozen = Frozen;
    type AdmissionError = u64;

    fn admit(&self, size: u64, charge: u64, overflow: bool) -> Result<Self::Block, u64> {
        self.admissions.borrow_mut().push((size, charge, overflow));
        if overflow || charge > 0x10000 {
            return Err(charge);
        }
        Ok(vec![0xa5; size as usize])
    }

    fn write(&self, block: &mut Vec<u8>, at: u64, bytes: &[u8]) {
        self.writes.borrow_mut().push((at, bytes.to_vec()));
        block[at as usize..][..bytes.len()].copy_from_slice(bytes);
    }

    fn read(&self, block: &Vec<u8>, at: u64, bytes: &mut [u8]) {
        bytes.copy_from_slice(&block[at as usize..][..bytes.len()]);
    }

    fn freeze(&self, mut block: Vec<u8>, used_size: u64) -> Frozen {
        self.freezes.set(self.freezes.get() + 1);
        block.truncate(used_size as usize);
        Frozen(block)
    }

    fn trim(&self, _: &Frozen, previous: u64, used: u64) {
        self.refunds.borrow_mut().push((previous, used));
    }

    fn checkpoint(&self) -> Result<(), Error> {
        if self.interrupt.get() {
            Err(Error::Interrupted)
        } else {
            Ok(())
        }
    }
}

fn leaf(mut frame: Frame<'_, '_, TestRegion>, n: u64) -> Result<Child, Error> {
    frame.scalar(Scalar::U8, n)?;
    frame.finish()
}

fn field(ty: FieldTy) -> Field {
    Field {
        name: String::new(),
        ty,
    }
}

fn row(width: Width, body: Body) -> Row {
    Row::new(Shape {
        name: "test".into(),
        presentation: Default::default(),
        repr: Repr::Compact(width),
        carried: Carried::Address,
        body,
        finalizer: None,
        clone: None,
        codec: None,
        key_codec: None,
        grant: 0,
        send: false,
        held: None,
    })
}

#[test]
fn matching_child_bits_cannot_claim_an_open_frame_or_replay_an_earlier_one() {
    let seq = FieldTy::SeqSpan(Box::new(FieldTy::Scalar(Scalar::U8)));
    let layout = StreamLayout::new(&[], &[], seq).unwrap();
    let region = TestRegion::default();
    let error = build(&layout, &region, 42, 64, |mut root| {
        assert_eq!(root.completed_count(), Ok(0));
        assert_eq!(
            root.append(|_| Ok(Child { id: 42, offset: 16 })),
            Err(Error::Bounds)
        );
        assert_eq!(root.append(|child| leaf(child, 9)), Err(Error::Bounds));
        root.finish()
    })
    .err();
    assert_eq!(error, Some(BuildError::Construction(Error::Bounds)));
    assert!(region.writes.borrow().is_empty());
    assert_eq!(region.freezes.get(), 0);

    let region = TestRegion::default();
    let error = build(&layout, &region, 42, 64, |mut root| {
        let mut old = None;
        root.append(|child| {
            let got = leaf(child, 7)?;
            old = Some(got);
            Ok(got)
        })?;
        assert_eq!(root.completed_count(), Ok(1));
        assert_eq!(
            root.append(|child| {
                leaf(child, 8)?;
                Ok(old.unwrap())
            }),
            Err(Error::Bounds)
        );
        root.finish()
    })
    .err();
    assert_eq!(error, Some(BuildError::Construction(Error::Bounds)));
    assert_eq!(&*region.writes.borrow(), &[(32, vec![7]), (33, vec![8])]);
    assert_eq!(region.freezes.get(), 0);
}

#[test]
fn fields_and_scalar_initialization_are_one_shot_and_in_order() {
    let scalar = FieldTy::Scalar(Scalar::U8);
    let shapes = [row(
        Width::U16,
        Body::Record(vec![field(scalar.clone()), field(scalar)]),
    )];
    let recipes = compute(&shapes).unwrap();
    let layout = StreamLayout::new(&shapes, &recipes, FieldTy::Inline(TypeRef(0))).unwrap();
    let region = TestRegion::default();
    let error = build(&layout, &region, 1, 24, |mut root| {
        assert_eq!(
            root.field(1, |_| panic!("out of order")),
            Err(Error::InvalidTransition)
        );
        root.field(0, |_| panic!("poisoned"))?;
        root.finish()
    })
    .err();
    assert_eq!(
        error,
        Some(BuildError::Construction(Error::InvalidTransition))
    );
    assert!(region.writes.borrow().is_empty());

    assert_eq!(
        build(&layout, &region, 2, 24, |mut root| {
            root.field(0, |child| leaf(child, 7))?;
            root.finish()
        })
        .err(),
        Some(BuildError::Construction(Error::InvalidTransition))
    );
    let error = build(&layout, &region, 3, 24, |mut root| {
        root.field(0, |mut child| {
            child.scalar(Scalar::U8, 8)?;
            child.scalar(Scalar::U8, 199)?;
            child.finish()
        })?;
        root.finish()
    })
    .err();
    assert_eq!(
        error,
        Some(BuildError::Construction(Error::InvalidTransition))
    );
    assert_eq!(&*region.writes.borrow(), &[(16, vec![7]), (16, vec![8])]);
    assert_eq!(region.freezes.get(), 0);
}

#[test]
fn nested_index_trailers_follow_the_committed_elements_at_the_root_width() {
    for width in Width::ALL {
        let w = width.bytes() as usize;
        let scalar = FieldTy::Scalar(Scalar::U8);
        let nested = FieldTy::IndexedSpan(Box::new(scalar));
        let inner = FieldTy::Inline(TypeRef(1));
        let shapes = [
            row(
                width,
                Body::Record(vec![field(FieldTy::IndexedSpan(Box::new(inner)))]),
            ),
            row(Width::U32, Body::Record(vec![field(nested)])),
        ];
        let recipes = compute(&shapes).unwrap();
        let layout = StreamLayout::new(&shapes, &recipes, FieldTy::Inline(TypeRef(0))).unwrap();
        let region = TestRegion::default();
        let extent = 9 * w + 1;
        let blob = build(&layout, &region, 15, 128, |mut root| {
            root.field(0, |mut outer| {
                outer.append(|mut wrap| {
                    wrap.field(0, |mut inner| {
                        inner.append(|child| leaf(child, 39))?;
                        inner.finish()
                    })?;
                    wrap.finish()
                })?;
                assert_eq!(outer.completed_count(), Ok(1));
                outer.append(|mut wrap| {
                    wrap.field(0, |child| child.finish())?;
                    wrap.finish()
                })?;
                assert_eq!(outer.completed_count(), Ok(2));
                outer.finish()
            })?;
            root.finish()
        })
        .unwrap()
        .finish_trim();
        let word = |at: usize| {
            let mut raw = [0; 8];
            raw[..w].copy_from_slice(&blob.0[16 + at..][..w]);
            u64::from_le_bytes(raw)
        };
        assert_eq!(&blob.0[..8], &(extent as u64).to_le_bytes());
        assert_eq!(&blob.0[8..16], &(w as u64).to_le_bytes());
        assert_eq!(blob.0.len(), 16 + extent);
        assert_eq!(word(0), 2);
        assert_eq!(word(w), (5 * w + 1) as u64);
        assert_eq!(word(2 * w), 1);
        assert_eq!(word(3 * w), 1);
        assert_eq!(blob.0[16 + 4 * w], 39);
        assert_eq!(word(4 * w + 1), 0);
        assert_eq!(word(5 * w + 1), 0);
        assert_eq!(word(6 * w + 1), 0);
        assert_eq!(word(7 * w + 1), 0);
        assert_eq!(word(extent - w), (3 * w + 1) as u64);
        assert_eq!(
            &*region.refunds.borrow(),
            &[(128, charge::round8(extent as u64).unwrap())]
        );
    }
}

#[test]
fn table_fit_and_bad_bulk_inputs_never_publish() {
    let seq = FieldTy::IndexedSpan(Box::new(FieldTy::Scalar(Scalar::U8)));
    let layout = StreamLayout::new(&[], &[], seq).unwrap();
    let region = TestRegion::default();
    let error = build(&layout, &region, 1, 24, |mut root| {
        root.append(|child| leaf(child, 11))?;
        root.finish()
    })
    .err();
    assert_eq!(error, Some(BuildError::Construction(Error::Overflow)));
    assert_eq!(&*region.writes.borrow(), &[(32, vec![11])]);

    let shapes = [row(
        Width::U16,
        Body::Record(vec![field(FieldTy::FixedSpan(Box::new(FieldTy::Scalar(
            Scalar::Bool,
        ))))]),
    )];
    let recipes = compute(&shapes).unwrap();
    let layout = StreamLayout::new(&shapes, &recipes, FieldTy::Inline(TypeRef(0))).unwrap();
    let error = build(&layout, &region, 2, 24, |mut root| {
        root.field(0, |mut child| {
            child.fixed_span(2, &[1, 2])?;
            child.finish()
        })?;
        root.finish()
    })
    .err();
    assert_eq!(error, Some(BuildError::Construction(Error::InvalidValue)));

    let text = StreamLayout::new(&[], &[], FieldTy::Text).unwrap();
    let error = build(&text, &region, 3, 64, |mut root| {
        root.push(&[0xC0, 0x80])?;
        root.finish()
    })
    .err();
    assert_eq!(error, Some(BuildError::Construction(Error::InvalidValue)));
    assert_eq!(&*region.writes.borrow(), &[(32, vec![11])]);
    assert_eq!(region.freezes.get(), 0);
}

#[test]
fn admission_and_recipe_checks_precede_any_callback() {
    let j = FieldTy::Inline(TypeRef(0));
    let shapes = [row(
        Width::U16,
        Body::Variant(vec![
            Case {
                name: "End".into(),
                fields: vec![],
            },
            Case {
                name: "Live".into(),
                fields: vec![field(FieldTy::SeqSpan(Box::new(j.clone())))],
            },
            Case {
                name: "Hidden".into(),
                fields: vec![field(FieldTy::Link(TypeRef(0)))],
            },
        ]),
    )];
    let recipes = compute(&shapes).unwrap();
    assert!(matches!(
        StreamLayout::new(&shapes, &recipes, j.clone()),
        Err(Error::InvalidLayout)
    ));
    let shapes = [row(
        Width::U16,
        Body::Record(vec![field(FieldTy::SeqSpan(Box::new(j.clone())))]),
    )];
    let recipes = compute(&shapes).unwrap();
    let layout = StreamLayout::new(&shapes, &recipes, j).unwrap();
    let region = TestRegion::default();
    let error = build(&layout, &region, 1, 65536, |_| panic!("width refusal")).err();
    assert_eq!(error, Some(BuildError::Construction(Error::Overflow)));
    assert!(region.admissions.borrow().is_empty());

    let layout = StreamLayout::new(&[], &[], FieldTy::Text).unwrap();
    let error = build(&layout, &region, 1, u64::MAX, |_| {
        panic!("admission refusal")
    })
    .err();
    assert_eq!(error, Some(BuildError::Admission(u64::MAX)));
    assert_eq!(&*region.admissions.borrow(), &[(u64::MAX, u64::MAX, true)]);
    assert!(region.writes.borrow().is_empty());
}

#[test]
fn an_inline_text_is_written_only_after_the_whole_field_fits() {
    let shapes = [row(Width::U16, Body::Record(vec![field(FieldTy::Text)]))];
    let recipes = compute(&shapes).unwrap();
    let layout = StreamLayout::new(&shapes, &recipes, FieldTy::Inline(TypeRef(0))).unwrap();
    let region = TestRegion::default();
    let send = |mut root: Frame<'_, '_, TestRegion>| {
        root.text_field(0, "é".as_bytes())?;
        root.finish()
    };
    assert_eq!(
        build(&layout, &region, 42, 3, send).err(),
        Some(BuildError::Construction(Error::Overflow))
    );
    assert!(region.writes.borrow().is_empty());
    let frozen = build(&layout, &region, 43, 4, send).unwrap().finish();
    assert_eq!(&frozen.0[16..], &[2, 0, 0xc3, 0xa9]);
    assert!(region.refunds.borrow().is_empty());
}
