use super::*;
use hirsel_core_ir::release_recipe::{MemberBinding, Placement, Role, Serve};

pub(in crate::code_admission::code_store) fn check(harness: &Harness) {
    let [
        [place_source, place_path, placement],
        [source, path, replay_error],
    ] = examples("tests/adapter_examples", 2);
    assert!(place_source.is_empty() && place_path.is_empty());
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
    check_export(harness, &placed, "tests/binding", &placement);

    let mut replay = Fixture::leaf();
    replay.add_factory(
        Role::Replay,
        super::super::fixture_body::replay_declaration(),
        false,
    );
    let mut module = hirsel_core_ir::text::parse(&source).unwrap();
    module.instances[0].definition = DefPath::from_full(&path).unwrap();
    let adapter = replay.module_body("adapter", module, vec![]);
    replay.group(&[(adapter, vec![])], 0);
    check_export(harness, &replay, "tests/adapter", &replay_error);
}
