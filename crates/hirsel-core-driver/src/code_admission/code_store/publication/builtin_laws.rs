use super::*;

pub(in crate::code_admission::code_store) fn check(harness: &Harness) {
    for [declarations, code, version, expected] in examples::<5, 4>("tests/builtin_examples", 3) {
        let mut fixture = Fixture::new("entry");
        let body = fixture.body("entry", "()", &declarations, &code);
        let slot = Binding::Builtin(version.parse().unwrap());
        fixture.recipe.exports[0].address = fixture.group(&[(body, vec![slot])], 0);
        let law = if declarations.is_empty() {
            "tests/builtin"
        } else {
            "tests/binding"
        };
        check_export(harness, &fixture, law, &expected);
    }
}
