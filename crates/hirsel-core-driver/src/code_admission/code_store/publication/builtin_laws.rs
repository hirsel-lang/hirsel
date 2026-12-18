use super::*;

pub(in crate::code_admission::code_store) fn check(harness: &Harness) {
    for (name, version, expected) in [
        ("core@1/arc/new", 2, ""),
        ("core@1/arc/new", 1, "builtin identity and version"),
        ("core@1/float/widen", 1, ""),
        ("core@1/float/widen", 2, "builtin identity and version"),
    ] {
        let mut fixture = Fixture::new("entry");
        let body = fixture.body("entry", "()", "", &format!("builtin_use {name}\nreturn"));
        fixture.recipe.exports[0].address =
            fixture.group(&[(body, vec![Binding::Builtin(version)])], 0);
        match harness.admit(&fixture).err() {
            None => assert_eq!(expected, ""),
            Some(AdmissionError::Unsupported(why)) => assert_eq!(why, expected),
            Some(other) => panic!("unexpected builtin refusal: {other:?}"),
        }
        fixture_source(
            &fixture,
            "tests/builtin",
            &format!("fn expected() -> String {{ {expected:?} }}"),
        );
    }

    let mut fixture = Fixture::new("entry");
    let body = fixture.body(
        "entry",
        "()",
        "inst n1 = app@1/main/helper [] []\nfn f1 = n1 g0 extern",
        "call f1 g0 ()\nreturn",
    );
    fixture.recipe.exports[0].address = fixture.group(&[(body, vec![Binding::Builtin(1)])], 0);
    let expected = "callable slot must bind to a member";
    assert!(
        matches!(harness.admit(&fixture), Err(AdmissionError::Binding(why)) if why == expected)
    );
    check_binding(&fixture, expected);
}
