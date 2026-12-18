use super::*;
use hirsel_code_admission::foreign::SealedArchive;
use hirsel_core_ir::decode::DecodeBudget;

fn field<'a>(input: &mut &'a [u8]) -> &'a [u8] {
    let len = u64::from_le_bytes(input.split_off(..8).unwrap().try_into().unwrap());
    input.split_off(..usize::try_from(len).unwrap()).unwrap()
}

fn archive_ref(raw: &[u8]) -> ObjectRef {
    ObjectRef {
        hash: ObjectKind::ForeignArchive.hash(raw),
        len: raw.len() as u64,
    }
}

pub(super) fn cases(fixture: &Fixture) {
    let source = fixture_code(fixture, "");
    let output = law_output(
        &source,
        &[
            "tests/fixture",
            "tests/foreign_rows",
            "tests/archive_objects",
            "tests/archive_examples",
        ],
    );
    let mut input = output.as_slice();
    let leaf = &fixture.recipe.foreign_modules[0];
    for (headers, count, refused) in [(false, 13, 9), (true, 14, 12)] {
        let mut rejected = 0;
        for i in 0..count {
            let raw = field(&mut input);
            let object = archive_ref(raw);
            assert_eq!(field(&mut input), object.hash.0);
            let target = std::str::from_utf8(field(&mut input)).unwrap();
            let expected = std::str::from_utf8(field(&mut input)).unwrap();
            let opened = SealedArchive::open(
                raw.to_vec(),
                object,
                &leaf.module,
                target,
                None,
                &DecodeBudget::fixture().debit(),
            );
            let result = opened.and_then(|archive| {
                if headers {
                    archive.check_headers(object, leaf, target, None)?;
                }
                Ok(())
            });
            match result {
                Ok(()) => assert!(expected.is_empty(), "archive {i}: expected {expected}"),
                Err(hirsel_code_admission::AdmissionError::Refused(why)) => {
                    assert!(!expected.is_empty());
                    assert_eq!(why, expected, "archive {i}");
                    rejected += 1;
                }
                Err(other) => panic!("unexpected archive refusal {i}: {other:?}"),
            }
        }
        assert_eq!(rejected, refused);
    }
    link_cases(leaf, &mut input);
    versioned_link(&mut input);
    assert!(input.is_empty());
}

fn link_cases(leaf: &hirsel_core_ir::release_recipe::ForeignLeaf, input: &mut &[u8]) {
    use hirsel_code_admission::foreign::{ArchiveOrigin, check_distinct_definitions};
    let a = field(input).to_vec();
    let b = field(input).to_vec();
    let expected = std::str::from_utf8(field(input)).unwrap();
    let first = archive_ref(&a);
    let second = archive_ref(&b);
    shared_pin(leaf, &a, first, input);
    let left = DefPath::from_full("app@1/a").unwrap();
    let right = DefPath::from_full("app@1/b").unwrap();
    let origin = ArchiveOrigin {
        object: first,
        module: &left,
        path: None,
    };
    let other = ArchiveOrigin {
        object: second,
        module: &right,
        path: None,
    };
    let budget = DecodeBudget::fixture();
    let debit = budget.debit();
    let one = SealedArchive::open(a, first, &left, TARGET, None, &debit).unwrap();
    let two = SealedArchive::open(b, second, &right, TARGET, None, &debit).unwrap();
    let repeated =
        check_distinct_definitions(vec![(&one, origin, &[]), (&one, origin, &[])], &debit).unwrap();
    assert_eq!(repeated.defined.len(), 1);
    let Err(hirsel_code_admission::AdmissionError::Refused(why)) =
        check_distinct_definitions(vec![(&one, origin, &[]), (&two, other, &[])], &debit)
    else {
        panic!("expected duplicate archive definition");
    };
    assert_eq!(why, expected);
}

fn versioned_link(input: &mut &[u8]) {
    use hirsel_code_admission::foreign::{ArchiveOrigin, check_distinct_definitions};
    use hirsel_code_admission::{AdmissionError, Limit};
    use hirsel_core_ir::decode::DecodeLimits;
    let raw = field(input).to_vec();
    let object = archive_ref(&raw);
    let module = DefPath::from_full("app@1/native").unwrap();
    let origin = ArchiveOrigin {
        object,
        module: &module,
        path: None,
    };
    let archive = SealedArchive::open(
        raw,
        object,
        &module,
        TARGET,
        None,
        &DecodeBudget::fixture().debit(),
    )
    .unwrap();
    // Two definitions, three provided names (default and qualified),
    // one unresolved import. Re-selecting this pin consumes no slots.
    let rows = || vec![(&archive, origin, &[] as &[String]); 2];
    let limits = |bytes, slots| {
        DecodeBudget::new(DecodeLimits {
            bytes,
            members: 8,
            slots,
            depth: 8,
            deadline: None,
        })
    };
    for _ in 0..6 {
        let used = u64::from_le_bytes(input.split_off(..8).unwrap().try_into().unwrap());
        let held = u64::from_le_bytes(input.split_off(..8).unwrap().try_into().unwrap());
        let cap = usize::try_from(used - 1).unwrap();
        let budget = limits(cap, 3);
        let debit = budget.debit();
        let Err(AdmissionError::Limit(Limit::DecodeBytes, ctx)) =
            check_distinct_definitions(rows(), &debit)
        else {
            panic!("expected link byte limit {cap}");
        };
        assert_eq!((ctx.used, ctx.limit), (Some(used), Some(cap as u64)));
        assert_eq!(debit.held_bytes() as u64, held);
    }
    let short = limits(384, 2);
    let Err(AdmissionError::Limit(Limit::Edges, ctx)) =
        check_distinct_definitions(rows(), &short.debit())
    else {
        panic!("expected unresolved import to exceed two slots");
    };
    assert_eq!((ctx.used, ctx.limit), (Some(3), Some(2)));
    let exact = limits(384, 3);
    let debit = exact.debit();
    let link = check_distinct_definitions(rows(), &debit).unwrap();
    assert_eq!(link.defined.len(), 2);
    assert_eq!(
        link.unresolved.into_iter().collect::<Vec<_>>(),
        [b"hfl_g@w".as_slice()]
    );
    assert_eq!(
        (exact.peak_bytes(), debit.held_bytes(), exact.used_slots()),
        (384, 192, 3)
    );
}

fn shared_pin(
    leaf: &hirsel_core_ir::release_recipe::ForeignLeaf,
    raw: &[u8],
    object: ObjectRef,
    input: &mut &[u8],
) {
    use hirsel_code_admission::{AdmissionError, foreign::ArchiveInputs};
    use hirsel_core_ids::ForeignThread;
    use hirsel_core_ir::release_recipe::ForeignCode;
    let budget = DecodeBudget::fixture();
    let debit = budget.debit();
    let mut inputs = ArchiveInputs::default();
    let mut first = leaf.clone();
    let ForeignCode::Native { targets, .. } = &mut first.code else {
        unreachable!()
    };
    targets[0].archive = object;
    inputs
        .admit(object, &first, TARGET, None, &debit, || Ok(raw.to_vec()))
        .unwrap();
    // 308 archive bytes plus 112 for the module row and 30 for "vulkan".
    assert_eq!(debit.held_bytes(), 450);
    let mut next = first.clone();
    next.module = DefPath::from_full("app@1/other").unwrap();
    inputs
        .admit(object, &next, TARGET, None, &debit, || {
            panic!("reopened pin")
        })
        .unwrap();
    assert_eq!(debit.held_bytes(), 592);
    assert_eq!(inputs.native_pins().count(), 1);
    for mode in [
        ForeignThread::Any,
        ForeignThread::Own,
        ForeignThread::Initial,
    ] {
        let mut candidate = next.clone();
        let ForeignCode::Native { thread, .. } = &mut candidate.code else {
            unreachable!()
        };
        *thread = mode;
        if mode == ForeignThread::Any {
            candidate.symbols = "other_".into();
        }
        let Err(AdmissionError::Refused(why)) =
            inputs.admit(object, &candidate, TARGET, None, &debit, || {
                panic!("reopened pin")
            })
        else {
            panic!("expected cached archive refusal for {mode:?}");
        };
        assert_eq!(why.as_bytes(), field(input));
        assert_eq!(debit.held_bytes(), 592);
    }
}
