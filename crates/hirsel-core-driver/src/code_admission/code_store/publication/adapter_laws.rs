use super::*;
use hirsel_core_ir::release_recipe::{MemberBinding, Placement, Role, Serve};

pub(in crate::code_admission::code_store) fn check(harness: &Harness) {
    let mut placed = Fixture::leaf();
    let entry = &mut placed.recipe.exports[0];
    let row = MemberBinding {
        identity: entry.identity.clone(),
        address: entry.address,
    };
    entry.role = Role::Serve(Serve::Place(Box::new(Placement {
        registration: row.clone(),
        schema: row.clone(),
        factory: row.clone(),
        activation: row,
    })));
    let expected = "Program root carries a placement";
    assert!(matches!(harness.admit(&placed), Err(AdmissionError::Binding(why)) if why == expected));
    check_binding(&placed, expected);

    let mut replay = Fixture::leaf();
    replay.add_factory(
        Role::Replay,
        super::super::fixture_body::replay_declaration(),
        false,
    );
    let mut module = hirsel_core_ir::text::parse(
        "core v1\nsig g0 = () -> ()\ninst n0 = app@1/main/adapter [] []\nfn f0 = n0 g0 {\nb0:\n  return\n}\n",
    ).unwrap();
    module.instances[0].definition = DefPath::from_full("app@1/main/factory$replay_entry").unwrap();
    let adapter = replay.module_body("adapter", module, vec![]);
    replay.group(&[(adapter, vec![])], 0);
    let expected = "invalid offline Replay adapter";
    let err = failure(harness.admit(&replay));
    assert!(
        matches!(&err, AdmissionError::Binding(why) if *why == expected),
        "{err:?}"
    );
    fixture_source(
        &replay,
        "tests/adapter",
        &format!("fn expected() -> String {{ {expected:?} }}"),
    );
}
