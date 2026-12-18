use super::*;

pub(in crate::code_admission::code_store) fn results(harness: &Harness) {
    let bad_description = "entry error description differs from its result shape";
    for (unit, exit, shown, expected) in [
        (true, false, None, ""),
        (
            true,
            false,
            Some(vec![0, 0, 0, 0, 2]),
            "unit entry differs from its result shape",
        ),
        (
            false,
            true,
            None,
            "entry exit status differs from its result shape",
        ),
        (false, false, None, bad_description),
        (
            false,
            false,
            Some(vec![0, 0, 0, 0, 7, 0, 0, 0, 0]),
            bad_description,
        ),
        (false, false, Some(vec![0, 0, 0, 0, 2, 0]), bad_description),
    ] {
        let mut fixture = Fixture::leaf();
        fixture.recipe.launch.unit = unit;
        fixture.recipe.launch.exit_status = exit;
        let row = fixture.recipe.bodies[0];
        let mut metadata = annex(&fixture, row);
        metadata.2 = shown;
        fixture.objects.remove(&ObjectKey {
            kind: ObjectKind::Annex,
            hash: row.annex.hash,
        });
        fixture.recipe.bodies[0].annex = fixture.object(ObjectKind::Annex, metadata.encode());
        let error = harness.admit(&fixture).err();
        match error {
            None => assert_eq!(expected, ""),
            Some(AdmissionError::Binding(why)) => assert_eq!(why, expected),
            Some(other) => panic!("unexpected launch refusal: {other:?}"),
        }
        check_binding(&fixture, expected);
    }
}
