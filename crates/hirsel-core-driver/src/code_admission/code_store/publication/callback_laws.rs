use super::*;
use hirsel_core_ids::launch::GrantKind;
use hirsel_core_ir::address::contained_address;
use hirsel_core_ir::release_recipe::{
    ContainedImport, ContainedImports, ForeignCode, ForeignFunction, ForeignLeaf, GrantBinding,
    MemberBinding,
};

fn candidate(source: &str, helper: &str) -> Fixture {
    let mut fixture = Fixture::new("entry");
    let mut slots = Vec::new();
    if !helper.is_empty() {
        let body = fixture.body("helper", "()", "", helper);
        slots.push(Binding::External(fixture.group(&[(body, vec![])], 0)));
    }
    let callback = fixture.module_body(
        "callback",
        hirsel_core_ir::text::parse(source).unwrap(),
        vec![],
    );
    let target = MemberBinding {
        identity: identity("callback"),
        address: fixture.group(&[(callback, slots)], 0),
    };
    let imports = ContainedImports {
        rows: vec![ContainedImport {
            namespace: "h".into(),
            field: "cb".into(),
            params: vec![],
            result: None,
            requesting: false,
            target,
        }],
        ..Default::default()
    };
    let function = ForeignFunction {
        identity: Identity::plain(DefPath::from_full("app@1/guest/run").unwrap()),
        header:
            "(core@1/core/Foreign[app@1/main/I])->core@1/core/Result[(),core@1/foreign/GuestStop]"
                .into(),
    };
    // These are binding refusals. Neither verifier may need an engine.
    let module = fixture.object(ObjectKind::ForeignArchive, b"\0asm\x01\0\0\0".to_vec());
    let address = contained_address(&function, "", module.hash.0, &imports);
    fixture.recipe.foreign_archives.push(module);
    fixture.recipe.foreign_modules.push(ForeignLeaf {
        module: DefPath::from_full("app@1/guest").unwrap(),
        symbols: String::new(),
        code: ForeignCode::Wasm { module, imports },
        functions: vec![function],
    });
    fixture.recipe.launch.grants.push(GrantBinding {
        ordinal: 0,
        kind: GrantKind::Foreign,
        values: vec!["app@1/main/I".into()],
        archive: Some(module),
        policy: None,
    });
    let entry = fixture.foreign_entry(
        "app@1/main/I",
        "inst n1 = app@1/guest/run [] []\nfn f1 = n1 g0 extern\n",
        "call f1 g0 (v0)\nreturn",
    );
    fixture.recipe.exports[0].address =
        fixture.group(&[(entry, vec![Binding::External(address)])], 0);
    fixture
}

pub(in crate::code_admission::code_store) fn check() {
    for [source, helper, expected] in examples::<3, 3>("tests/callback_examples", 3) {
        let fixture = candidate(&source, &helper);
        check_export(&Harness::new(LARGE), &fixture, "tests/callback", &expected);
    }
}
