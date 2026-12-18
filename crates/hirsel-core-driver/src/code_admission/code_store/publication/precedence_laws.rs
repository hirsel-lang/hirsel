use super::*;

pub(in crate::code_admission::code_store) fn precedence(harness: &Harness) {
    // All four candidates carry the same invalid operation. Closure,
    // export, slot and launch errors win before a deferred WF failure.
    let mut broken = Fixture::new("entry");
    let row = broken.body(
        "entry",
        "()",
        "",
        "v0: u64 = const 8\nv1: u64 = neg v0\nreturn",
    );
    broken.recipe.exports[0].address = broken.group(&[(row, vec![Binding::Builtin(1)])], 0);
    let count = "group binding count differs from the body slots";
    assert!(matches!(harness.admit(&broken), Err(AdmissionError::Binding(why)) if why == count));
    check_binding(&broken, count);
    broken.recipe.exports[0].signature = ContentHash([9; 32]);
    let export = "export differs from its member";
    assert!(matches!(harness.admit(&broken), Err(AdmissionError::Binding(why)) if why == export));
    check_binding(&broken, export);
    let spare = broken.body("spare", "()", "", "return");
    let error = failure(harness.admit(&broken));
    assert!(matches!(error, AdmissionError::Extra(hash) if hash == spare.body.hash));
    reachability(&broken, spare.body.hash);

    let mut bad_launch = Fixture::new("entry");
    let row = bad_launch.body(
        "entry",
        "()",
        "",
        "v0: u64 = const 8\nv1: u64 = neg v0\nreturn",
    );
    bad_launch.recipe.exports[0].address = bad_launch.group(&[(row, vec![])], 0);
    let unmasked = failure(harness.admit(&bad_launch));
    assert!(
        matches!(unmasked, AdmissionError::InvalidCoreIr(ref why) if why == "f0: b0: Neg on Scalar(U64)"),
        "{unmasked:?}"
    );
    check_wf(&bad_launch, "f0: b0: Neg on Scalar(U64)");
    bad_launch.recipe.launch.unit = true;
    let launch = "unit entry differs from its result shape";
    assert!(
        matches!(harness.admit(&bad_launch), Err(AdmissionError::Binding(why)) if why == launch)
    );
    check_binding(&bad_launch, launch);

    // Pack exactly the smaller digest. The loose member must be
    // verified first, regardless of which function sorts first.
    let mut mixed = Fixture::new("entry");
    let leaf = mixed.body(
        "f",
        "()",
        "",
        "v0: u64 = const 4\nv1: u64 = min_number v0, v0\nreturn",
    );
    let target = mixed.group(&[(leaf, vec![])], 0);
    let entry = mixed.body(
        "entry",
        "()",
        &uses("f"),
        "v0: u64 = const 8\nv1: u64 = neg v0\ncall f1 g0 ()\nreturn",
    );
    mixed.recipe.exports[0].address = mixed.group(&[(entry, vec![Binding::External(target)])], 0);
    let loose = mixed.recipe.bodies.pop().unwrap();
    let packed = mixed.recipe.bodies[0];
    mixed.pack();
    for (kind, hash) in [
        (ObjectKind::Body, packed.body.hash),
        (ObjectKind::Annex, packed.annex.hash),
    ] {
        mixed.objects.remove(&ObjectKey { kind, hash });
    }
    mixed.recipe.bodies.push(loose);
    let expected = if loose.body.hash == entry.body.hash {
        "f0: b0: Neg on Scalar(U64)"
    } else {
        "f0: b0: MinNumber on Scalar(U64)"
    };
    let err = failure(harness.admit(&mixed));
    assert!(
        matches!(err, AdmissionError::InvalidCoreIr(ref why) if why == expected),
        "{err:?}"
    );
    check_wf(&mixed, expected);
}

fn check_wf(fixture: &Fixture, expected: &str) {
    fixture_source(
        fixture,
        "tests/unmasked",
        &format!("fn expected() -> String {{ {expected:?} }}"),
    );
}

pub(in crate::code_admission::code_store) fn conflict(fixture: &Fixture) {
    fixture_source(
        fixture,
        "tests/conflict",
        &format!("fn pairs() -> u64 {{ {} }}", fixture.recipe.bodies.len()),
    );
}

pub(in crate::code_admission::code_store) fn bound_static() {
    // Binding u64 produces exactly eight aligned bytes. They can hold
    // the length of an empty computed string, but no nonempty payload.
    use hirsel_core_ir::{StaticValue, static_data, text};
    let source = r#"core v1
type t0 = scoped "app@1/main/Buf" { items: seq u8 }
static d0 = computed u64 app@1/main/limit
sig g0 = () -> ()
inst n0 = app@1/main/entry [] []
fn f0 = n0 g0 {
  slot s0 = t0
  addr a0 = s0 : t0
b0:
  live s0
  address a0
  carrier a0 static_computed d0
  dead s0
  return
}
"#;
    let harness = Harness::new(LARGE);
    let build = |text: &str, bits: u64| {
        let (_, claim) = Fixture::constant(bits, None);
        let mut f = Fixture::new("entry");
        let body = f.module_body("entry", text::parse(text).unwrap(), Vec::new());
        let value = f.object(
            ObjectKind::Value,
            static_data::encode_value_object(claim, &StaticValue::Bits(bits)),
        );
        f.recipe.values.push(value);
        f.recipe.exports[0].address = f.group(&[(body, vec![Binding::Value(claim)])], 0);
        f
    };
    let valid = build(source, 0);
    harness.admit(&valid).unwrap();
    constant_slot(&valid, false);
    let mut invalid = build(source, 1);
    assert_eq!(valid.recipe.bodies, invalid.recipe.bodies);
    let wrong = build(&source.replace("seq u8", "seq u16"), 0);
    let check = |fixture: &Fixture, expected: &str| {
        let err = failure(harness.admit(fixture));
        assert!(
            matches!(err, AdmissionError::InvalidCoreIr(ref why) if why == expected),
            "{err:?}"
        );
        check_wf(fixture, expected);
    };
    let expected = "f0: b0: d0: carrier static_computed requires computed static";
    check(&invalid, expected);
    check(
        &wrong,
        "f0: b0: a0: carrier static_computed requires seq u8",
    );
    // The publication stream lists the pack in place of its loose pair.
    let pair = invalid.recipe.bodies[0];
    invalid.pack();
    for (kind, hash) in [
        (ObjectKind::Body, pair.body.hash),
        (ObjectKind::Annex, pair.annex.hash),
    ] {
        invalid.objects.remove(&ObjectKey { kind, hash });
    }
    check(&invalid, expected);
    invalid.recipe.launch.unit = true;
    let launch = "unit entry differs from its result shape";
    assert!(matches!(harness.admit(&invalid), Err(AdmissionError::Binding(why)) if why == launch));
    check_binding(&invalid, launch);
}
