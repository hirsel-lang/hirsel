use super::*;

fn pack(fixture: &mut Fixture) {
    let pair = fixture.recipe.bodies[0];
    fixture.pack();
    for (kind, hash) in [
        (ObjectKind::Body, pair.body.hash),
        (ObjectKind::Annex, pair.annex.hash),
    ] {
        fixture.objects.remove(&ObjectKey { kind, hash });
    }
}

pub(in crate::code_admission::code_store) fn precedence(harness: &Harness) {
    let cases = examples::<6, 3>("tests/precedence_examples", 6);
    let mut broken = Fixture::new("entry");
    let row = broken.body("entry", "()", "", &cases[0][0]);
    broken.recipe.exports[0].address = broken.group(&[(row, vec![Binding::Builtin(1)])], 0);
    check_export(harness, &broken, "tests/binding", &cases[0][2]);
    broken.recipe.exports[0].signature = ContentHash([9; 32]);
    check_export(harness, &broken, "tests/binding", &cases[1][2]);
    let spare = broken.body("spare", "()", "", &cases[2][1]);
    assert_eq!(cases[2][2], "Extra");
    let error = failure(harness.admit(&broken));
    assert!(matches!(error, AdmissionError::Extra(hash) if hash == spare.body.hash));
    reachability(&broken, spare.body.hash);

    let mut bad_launch = Fixture::new("entry");
    let row = bad_launch.body("entry", "()", "", &cases[3][0]);
    bad_launch.recipe.exports[0].address = bad_launch.group(&[(row, vec![])], 0);
    check_export(harness, &bad_launch, "tests/unmasked", &cases[3][2]);
    bad_launch.recipe.launch.unit = true;
    check_export(harness, &bad_launch, "tests/binding", &cases[4][2]);

    // Pack exactly the smaller digest and check the other first.
    let mut mixed = Fixture::new("entry");
    let [caller, callee, min] = &cases[5];
    let leaf = mixed.body("f", "()", "", callee);
    let target = mixed.group(&[(leaf, vec![])], 0);
    let entry = mixed.body("entry", "()", &uses("f"), caller);
    mixed.recipe.exports[0].address = mixed.group(&[(entry, vec![Binding::External(target)])], 0);
    let loose = mixed.recipe.bodies.pop().unwrap();
    pack(&mut mixed);
    mixed.recipe.bodies.push(loose);
    let expected = if loose.body.hash == entry.body.hash {
        &cases[3][2]
    } else {
        min
    };
    check_export(harness, &mixed, "tests/unmasked", expected);
}

pub(in crate::code_admission::code_store) fn conflict(fixture: &Fixture) {
    fixture_source(
        fixture,
        "tests/conflict",
        &format!("fn pairs() -> u64 {{ {} }}", fixture.recipe.bodies.len()),
    );
}

pub(in crate::code_admission::code_store) fn bound_static() {
    use hirsel_core_ir::{StaticValue, static_data, text};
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
    let mut original = None;
    for [source, bits, mode, reason] in examples::<5, 4>("tests/static_examples", 4) {
        let mut fixture = build(&source, bits.parse().unwrap());
        if reason.is_empty() {
            harness.admit(&fixture).unwrap();
            constant_slot(&fixture, false);
            original = Some(fixture.recipe.bodies);
            continue;
        }
        if bits == "1" {
            assert_eq!(original.as_ref().unwrap(), &fixture.recipe.bodies);
        }
        match mode.as_str() {
            "packed" | "unit" => pack(&mut fixture),
            "loose" => {}
            _ => panic!("unexpected mode {mode}"),
        }
        fixture.recipe.launch.unit = mode == "unit";
        let law = if fixture.recipe.launch.unit {
            "tests/binding"
        } else {
            "tests/unmasked"
        };
        check_export(&harness, &fixture, law, &reason);
    }
}
