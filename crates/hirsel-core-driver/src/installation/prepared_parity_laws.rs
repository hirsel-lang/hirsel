use super::*;
use crate::code_admission::{
    AdmissionError, AdmissionLimits, BackendSemantics, EngineTag, Limit, NativeSemantics,
    ObjectKey, ObjectKind, admit_local_installed,
};
use crate::code_store::CodeStore;
use crate::test_fixtures::admission::{Fixture, TARGET, limits};
use hirsel_compiler_id::IDENTITY as COMPILER;
use hirsel_core_ir::address::Binding;
use hirsel_core_ir::normal::{self, PackedClosureBuilder};
use hirsel_core_ir::release_recipe::{Backend, BodyRef, GrantBinding, Recipe};
use std::cell::RefCell;
use std::collections::BTreeSet;

struct Observe {
    tags: RefCell<BTreeSet<EngineTag>>,
    deny: Option<EngineTag>,
}

impl BackendSemantics for Observe {
    fn supports_target(&self, backend: Backend, target: &str) -> bool {
        NativeSemantics.supports_target(backend, target)
    }

    fn supports_builtin(
        &self,
        backend: Backend,
        identity: &hirsel_core_ir::Identity,
        v: u32,
    ) -> bool {
        NativeSemantics.supports_builtin(backend, identity, v)
    }

    fn supports_tag(&self, backend: Backend, tag: EngineTag) -> bool {
        self.tags.borrow_mut().insert(tag);
        Some(tag) != self.deny && NativeSemantics.supports_tag(backend, tag)
    }
}

fn make_install(root: &Path, fixture: &Fixture, fixed: &[(BodyRef, Bound<'_>)]) -> ContentHash {
    let image = ContentHash::of_bytes(b"checked fixed dependencies");
    let supply = vec![super::prepared_laws::app_supply(false)];
    let mut library = PreparedLibrary::new(COMPILER.0, image, TARGET, supply);
    for (pair, bound) in fixed {
        let bound = Bound {
            values: bound.values,
            hashes: bound.hashes,
        };
        super::prepared_laws::verify(&mut library, fixture, pair, bound);
    }
    let record = library.publish(root).unwrap();
    let mut registration = Registration::default();
    registration.select(
        TARGET,
        PreparedSelection {
            directory: PathBuf::from("checked"),
            image,
            record,
        },
    );
    registration.write(root).unwrap();
    record
}

fn pack(fixture: &mut Fixture, selected: &[ContentHash]) {
    let mut builder = PackedClosureBuilder::default();
    for row in &mut fixture.recipe.bodies {
        row.pack = selected.contains(&row.body.hash).then_some(0);
        if row.pack.is_some() {
            builder
                .add_body(
                    row.body.hash,
                    &fixture.objects[&ObjectKey {
                        kind: ObjectKind::Body,
                        hash: row.body.hash,
                    }],
                    &fixture.objects[&ObjectKey {
                        kind: ObjectKind::Annex,
                        hash: row.annex.hash,
                    }],
                )
                .unwrap();
        }
    }
    let bytes = crate::code_admission::packed::compress_pack(&builder.encode()).unwrap();
    fixture.recipe.packs = vec![fixture.object(ObjectKind::Body, bytes)];
}

fn run(
    installed: &Installed,
    store: &CodeStore,
    recipe: &Recipe,
    limits: &AdmissionLimits,
    deny: Option<EngineTag>,
) -> (
    Result<crate::code_admission::VerifiedParts, AdmissionError>,
    BTreeSet<EngineTag>,
    [u64; 5],
) {
    let root = store
        .put(ObjectKind::Recipe, &recipe.encode())
        .unwrap()
        .hash;
    let semantics = Observe {
        tags: Default::default(),
        deny,
    };
    crate::meter::trace::begin();
    let result = admit_local_installed(COMPILER, store, root, limits, &semantics, installed)
        .map(|release| release.into_parts());
    let counts = [
        "admission packs decoded",
        "admission pairs decoded",
        "admission body WF checks",
        "admission installed pairs",
        "admission pack bodies unpacked",
    ]
    .map(crate::meter::trace::work);
    (result, semantics.tags.into_inner(), counts)
}

#[test]
fn mixed_prepared_admission_matches_full_verification() {
    use hirsel_core_ids::launch::GrantKind;
    use hirsel_core_ir::static_data::{self, StaticValue};
    let prefix = tempfile::tempdir().unwrap();
    let mut fixture = Fixture::new("entry");
    let leaf = fixture.body("leaf", "()", "", "return");
    let leaf_addr = fixture.group(&[(leaf, vec![])], 0);
    let fixed = fixture.body(
        "fixed",
        "()",
        "inst n1 = app@1/main/leaf [] []\nfn f1 = n1 g0 extern\n",
        "step\ncall f1 g0 ()\nreturn",
    );
    let fixed_addr = fixture.group(&[(fixed, vec![Binding::External(leaf_addr)])], 0);
    let entry = hirsel_core_ir::text::parse(
        r#"core v1
static d0 = computed u64 app@1/main/limit
sig g0 = () -> ()
inst n0 = app@1/main/entry [] []
inst n1 = app@1/main/fixed [] []
fn f0 = n0 g0 {
b0:
  step
  call f1 g0 ()
  v0: ptr(static d0) = static d0
  return
}
fn f1 = n1 g0 extern
"#,
    )
    .unwrap();
    let hirsel_core_ir::Static::Computed { ty, .. } = &entry.statics[0] else {
        panic!("computed value")
    };
    let recipes = hirsel_core_layout::compute(&entry.types).unwrap();
    let closure = static_data::value_closure(&entry, ty).unwrap();
    let claim = static_data::value_hash(closure, ty, &StaticValue::Bits(5), &entry.types, &recipes);
    let entry = fixture.module_body("entry", entry, vec![]);
    fixture.recipe.exports[0].address = fixture.group(
        &[(
            entry,
            vec![Binding::External(fixed_addr), Binding::Value(claim)],
        )],
        0,
    );
    let value = |value| static_data::encode_value_object(claim, &StaticValue::Bits(value));
    fixture.recipe.values = vec![fixture.object(ObjectKind::Value, value(5))];
    let unbound = || super::prepared_laws::UNBOUND;
    let record = make_install(
        prefix.path(),
        &fixture,
        &[(leaf, unbound()), (fixed, unbound())],
    );
    let installed = Installed::at(prefix.path()).unwrap().unwrap();
    let store = CodeStore::new(prefix.path().join("producer"));
    let mut limits = limits();
    limits.nesting = hirsel_core_ir::decode::NESTING;
    pack(&mut fixture, &[entry.body.hash]);
    for (key, bytes) in &fixture.objects {
        store.put(key.kind, bytes).unwrap();
    }

    let both = |recipe: &Recipe, limits: &AdmissionLimits, deny| {
        let (full, full_tags, full_work) = run(&installed, &store, recipe, limits, deny);
        let mut prepared = recipe.clone();
        prepared.prepared = vec![record];
        let (mixed, tags, mixed_work) = run(&installed, &store, &prepared, limits, deny);
        assert_eq!(tags, full_tags);
        match (full, mixed) {
            (Ok((_, full, groups, bodies, reached)), Ok((_, mixed, g, b, r))) => {
                assert_eq!(full.exports, mixed.exports);
                assert_eq!(
                    groups.iter().map(|g| g.encode()).collect::<Vec<_>>(),
                    g.iter().map(|g| g.encode()).collect::<Vec<_>>()
                );
                assert_eq!((bodies, reached), (b, r));
                (Ok(()), full_work, mixed_work)
            }
            (Err(full), Err(mixed)) => {
                assert_eq!(
                    std::mem::discriminant(&full),
                    std::mem::discriminant(&mixed),
                    "{full:?} versus {mixed:?}"
                );
                (Err(mixed), full_work, mixed_work)
            }
            (full, mixed) => panic!(
                "verification disagrees: {:?} versus {:?}",
                full.err(),
                mixed.err()
            ),
        }
    };
    let (result, full, mixed) = both(&fixture.recipe, &limits, None);
    result.unwrap();
    assert_eq!(full, [1, 3, 3, 0, 1]);
    assert_eq!(mixed, [1, 1, 1, 2, 1]);

    let mut loose = fixture.recipe.clone();
    loose.packs.clear();
    for pair in &mut loose.bodies {
        pair.pack = None;
    }
    let (result, full, mixed) = both(&loose, &limits, None);
    result.unwrap();
    assert_eq!(full, [0, 3, 3, 0, 0]);
    assert_eq!(mixed, [0, 1, 1, 2, 0]);

    let mut prepared = fixture.recipe.clone();
    prepared.prepared = vec![record];
    let root = Recipe::hash(&prepared.encode());
    let budget = crate::code_admission::limits::budget(&limits, None);
    let held = budget.debit();
    let indexes = installed
        .prepared_objects(COMPILER, TARGET, record, &held)
        .unwrap();
    let listing =
        hirsel_code_admission::listing::listed_objects(root, &prepared, &limits, &held).unwrap();
    for evidence in [
        None,
        Some(hirsel_code_admission::prepared::PreparedEvidence(
            &indexes.libraries,
        )),
    ] {
        let cancelled =
            crate::code_admission::limits::budget(&limits, Some(std::time::Instant::now()));
        let result = hirsel_code_admission::verify_release::<()>(
            root,
            &prepared,
            listing.keys().copied(),
            &cancelled.debit(),
            &NativeSemantics,
            hirsel_code_admission::VerifyCore::Admission,
            evidence,
            |_, _, _| panic!("a cancelled admission read an object"),
            |_, _| panic!("a cancelled admission linked archives"),
        );
        assert!(matches!(
            result,
            Err(AdmissionError::Limit(Limit::Deadline, _))
        ));
    }

    let mut bad = fixture.recipe.clone();
    bad.values = vec![store.put(ObjectKind::Value, &value(6)).unwrap()];
    assert!(matches!(
        both(&bad, &limits, None).0,
        Err(AdmissionError::Binding(
            "a value object differs from the value its slot binds"
        ))
    ));
    let mut bad = fixture.recipe.clone();
    bad.launch.grants.push(GrantBinding {
        ordinal: 0,
        kind: GrantKind::Clock,
        values: vec!["Clock".into()],
        archive: None,
        policy: None,
    });
    assert!(matches!(
        both(&bad, &limits, None).0,
        Err(AdmissionError::Binding(
            "launch grant ordinals differ from entry parameters"
        ))
    ));
    let mut bad = fixture.recipe.clone();
    bad.bodies.retain(|pair| pair.body.hash != leaf.body.hash);
    assert!(matches!(
        both(&bad, &limits, None).0,
        Err(AdmissionError::Missing(_))
    ));
    let denied = EngineTag::Terminator(normal::terminator_tag(
        &hirsel_core_ir::Terminator::Return(hirsel_core_ir::PoolRange::EMPTY),
    ));
    assert!(matches!(
        both(&fixture.recipe, &limits, Some(denied)).0,
        Err(AdmissionError::Unsupported("engine operation tag"))
    ));
    let mut bad = fixture.recipe.clone();
    let fixed_row = bad
        .bodies
        .iter_mut()
        .find(|pair| pair.body.hash == fixed.body.hash)
        .unwrap();
    let mut annex = normal::Annex::read_frame(
        &fixture.objects[&ObjectKey {
            kind: ObjectKind::Annex,
            hash: fixed.annex.hash,
        }],
        2,
        &hirsel_core_ir::decode::DecodeBudget::fixture().debit(),
    )
    .unwrap();
    annex.2 = Some(vec![1]);
    fixed_row.annex = store.put(ObjectKind::Annex, &annex.encode()).unwrap();
    let (result, _, work) = both(&bad, &limits, None);
    assert!(matches!(
        result,
        Err(AdmissionError::Malformed("annex does not match body"))
    ));
    assert_eq!(work[1], 1, "changed annex takes the body decoder");

    let mut tighter = limits;
    tighter.edges = 5;
    assert!(matches!(
        both(&fixture.recipe, &tighter, None).0,
        Err(AdmissionError::Limit(Limit::Edges, _))
    ));
    pack(&mut fixture, &[entry.body.hash, fixed.body.hash]);
    fixture.publish_object(&store, ObjectKind::Body, fixture.recipe.packs[0]);
    let (result, full, mixed) = both(&fixture.recipe, &limits, None);
    result.unwrap();
    assert_eq!(full[..4], [1, 3, 3, 0]);
    assert_eq!(mixed[..4], [1, 2, 1, 2]);
    assert_eq!(
        (full[4], mixed[4]),
        (2, 1),
        "only the uncovered entry unpacks"
    );

    pack(&mut fixture, &[leaf.body.hash, fixed.body.hash]);
    fixture.publish_object(&store, ObjectKind::Body, fixture.recipe.packs[0]);
    let (result, full, mixed) = both(&fixture.recipe, &limits, None);
    result.unwrap();
    assert_eq!(
        (full[4], mixed[4]),
        (2, 0),
        "a fully installed pack unpacks no body"
    );
    assert_eq!(mixed[2], 1, "only the uncovered entry is checked");
}

/// A recipe whose entry calls `limited`, a library body reading the
/// constant `app@1/main/limit` bound to `value`.
fn constant_fixture(value: u64) -> (Fixture, BodyRef, ContentHash, hirsel_core_ids::DefPath) {
    use hirsel_core_ir::static_data::{self, StaticValue};
    let mut fixture = Fixture::new("entry");
    let module = hirsel_core_ir::text::parse(
        r#"core v1
static d0 = computed u64 app@1/main/limit
sig g0 = () -> ()
inst n0 = app@1/main/limited [] []
fn f0 = n0 g0 {
b0:
  step
  v0: ptr(static d0) = static d0
  return
}
"#,
    )
    .unwrap();
    let hirsel_core_ir::Static::Computed { ty, constant } = &module.statics[0] else {
        panic!("computed value")
    };
    let recipes = hirsel_core_layout::compute(&module.types).unwrap();
    let closure = static_data::value_closure(&module, ty).unwrap();
    let bits = StaticValue::Bits(value);
    let hash = static_data::value_hash(closure, ty, &bits, &module.types, &recipes);
    let path = constant.clone();
    let limited = fixture.module_body("limited", module, vec![]);
    let limited_addr = fixture.group(&[(limited, vec![Binding::Value(hash)])], 0);
    let entry = fixture.body(
        "entry",
        "()",
        "inst n1 = app@1/main/limited [] []\nfn f1 = n1 g0 extern\n",
        "step\ncall f1 g0 ()\nreturn",
    );
    fixture.recipe.exports[0].address =
        fixture.group(&[(entry, vec![Binding::External(limited_addr)])], 0);
    fixture.recipe.values = vec![fixture.object(
        ObjectKind::Value,
        static_data::encode_value_object(hash, &bits),
    )];
    (fixture, limited, hash, path)
}

#[test]
fn fixed_constants_install_and_changed_values_reverify() {
    use hirsel_core_ir::static_data::StaticValue;
    let prefix = tempfile::tempdir().unwrap();
    let (fixture, limited, five, path) = constant_fixture(5);
    let values = [(path, StaticValue::Bits(5))];
    let bound = Bound {
        values: &values,
        hashes: &[five],
    };
    let record = make_install(prefix.path(), &fixture, &[(limited, bound)]);
    let installed = Installed::at(prefix.path()).unwrap().unwrap();
    let mut limits = limits();
    limits.nesting = hirsel_core_ir::decode::NESTING;
    let admit = |fixture: &Fixture| {
        let store = CodeStore::new(prefix.path().join("producer"));
        for (key, bytes) in &fixture.objects {
            store.put(key.kind, bytes).unwrap();
        }
        let mut recipe = fixture.recipe.clone();
        recipe.prepared = vec![record];
        let (result, _, work) = run(&installed, &store, &recipe, &limits, None);
        result.unwrap();
        let replayed = crate::meter::trace::work("admission prepared constant pairs");
        (work[2], work[3], replayed)
    };
    assert_eq!(
        admit(&fixture),
        (1, 1, 1),
        "the fixed value binds without a body check"
    );
    let (changed, changed_limited, ..) = constant_fixture(6);
    assert_eq!(changed_limited, limited, "the body does not hold its value");
    assert_eq!(
        admit(&changed),
        (2, 1, 0),
        "a changed value checks the body it binds"
    );
}
