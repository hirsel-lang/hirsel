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
