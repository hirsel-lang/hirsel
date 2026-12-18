use super::*;

pub(in crate::code_admission::code_store) fn results(harness: &Harness) {
    for [unit, exit, shown, expected] in examples::<6, 4>("tests/launch_examples", 5) {
        let mut fixture = Fixture::leaf();
        fixture.recipe.launch.unit = unit.parse().unwrap();
        fixture.recipe.launch.exit_status = exit.parse().unwrap();
        let row = fixture.recipe.bodies[0];
        let mut metadata = annex(&fixture, row);
        metadata.2 = (!shown.is_empty()).then(|| {
            shown
                .split_ascii_whitespace()
                .map(|n| n.parse().unwrap())
                .collect()
        });
        fixture.objects.remove(&ObjectKey {
            kind: ObjectKind::Annex,
            hash: row.annex.hash,
        });
        fixture.recipe.bodies[0].annex = fixture.object(ObjectKind::Annex, metadata.encode());
        check_export(harness, &fixture, "tests/binding", &expected);
    }
}
