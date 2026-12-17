// Exercise the Hirsel readers with real writer output. No receipt or expected
// result is obtained from the Rust admission path.
use super::*;
use hirsel_pkg::publication_closure::{Key, write_bundle_prefix, write_member_prefix};

fn bytes_literal(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut out = String::from("b\"");
    for byte in bytes {
        write!(out, "\\x{byte:02x}").unwrap();
    }
    out.push('"');
    out
}

fn evaluate(source: &str, law: &str) {
    use crate::{CheckRequest, Driver, Meter, package};
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = tempfile::tempdir().unwrap();
    let mut req = CheckRequest::libraries(&root.join("core"), &dir.path().join("store")).unwrap();
    let mut app = crate::tests::request(source, dir.path())
        .inputs
        .packages
        .remove(0);
    app.dependencies = vec![package("core"), package("std")];
    let path = root.join("compiler/hirsel-code-admission");
    let mut files: Vec<_> = fs::read_dir(&path)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|file| file.extension().is_some_and(|s| s == "hirsel"))
        .collect();
    files.sort();
    files.push(path.join(format!("{law}.hirsel")));
    for file in files {
        app.sources.push(hirsel_core_resolve::ModuleSource::disk(
            file,
            vec!["main".into()],
            false,
        ));
    }
    req.inputs.packages.push(app);
    let product = Driver::new(COMPILER)
        .check(req, &mut Meter::new(false))
        .unwrap();
    assert!(
        product.accepted(),
        "{:?} {:?}",
        product.diagnostics,
        product.incomplete
    );
    let entry = identity("check_inventory");
    let units = product
        .units([entry.clone()], crate::InstanceLimit::fixed(65536))
        .unwrap();
    let (module, function) = units.joined(&entry).unwrap();
    let report = hirsel_core_eval::run(&module, function, &[], 32 << 20);
    assert!(
        matches!(&report.outcome, hirsel_core_eval::Outcome::Returned(v) if v.as_slice() == [0]),
        "{law}: {:?}",
        report.outcome
    );
}

fn bundle(root: Key, rows: &[(Key, &[u8])]) -> String {
    let mut out = Vec::new();
    write_bundle_prefix(&mut out, root, rows.len()).unwrap();
    for (key, data) in rows {
        write_member_prefix(&mut out, *key, data.len()).unwrap();
        out.extend_from_slice(data);
    }
    bytes_literal(&out)
}

fn fixture_source(fixture: &Fixture, law: &str, extra: &str) {
    let recipe = fixture.recipe.encode();
    let root = Key {
        kind: 3,
        digest: Recipe::hash(&recipe).0,
    };
    let mut rows: Vec<_> = fixture
        .objects
        .iter()
        .map(|(key, data)| {
            (
                Key {
                    kind: key.kind.code(),
                    digest: key.hash.0,
                },
                data.as_slice(),
            )
        })
        .collect();
    rows.push((root, &recipe));
    rows.sort_by_key(|row| row.0);
    let complete = bundle(root, &rows);
    let expected = root.digest;
    let n = recipe.len();
    let variants = if law == "tests/inventory" {
        let first = rows.remove(0);
        assert_eq!(first.0.kind, 0);
        let absent = first.0.digest;
        let missing = bundle(root, &rows);
        rows.insert(0, first);
        rows.push((
            Key {
                kind: 4,
                digest: [125; 32],
            },
            b"extra",
        ));
        let extra = bundle(root, &rows);
        rows[1] = first;
        let duplicate = bundle(root, &rows);
        format!(
            r#"
fn withheld() -> Inline[u8, 32] {{ {absent:?} }}
fn missing() -> Bytes {{ {missing} }}
fn extra() -> Bytes {{ {extra} }}
fn duplicate() -> Bytes {{ {duplicate} }}
"#
        )
    } else {
        String::new()
    };
    evaluate(
        &format!(
            r#"
fn complete() -> Bytes {{ {complete} }}
fn recipe_size() -> u64 {{ {n} }}
fn root() -> Inline[u8, 32] {{ {expected:?} }}
fn limits() -> Limits {{
    Limits(recipe_bytes: 4096, closure_objects: 8, object_bytes: 4096,
           decoded_bytes: 65536, members: 8, edges: 8, nesting: 8)
}}
{variants}
{extra}
"#
        ),
        law,
    );
}

pub(super) fn exact_inventory() {
    use hirsel_core_ir as ir;
    use hirsel_core_layout as layout;
    // Changes in Rust row layout change the reference receiver's debit.
    // Keep this check beside the independent Hirsel boundary cases.
    assert_eq!(size_of::<ir::StaticValue>(), 32);
    assert_eq!(size_of::<layout::Shape>(), 184);
    assert_eq!(size_of::<layout::FieldTy>(), 24);
    assert_eq!(size_of::<ir::Signature>(), 88);
    assert_eq!(size_of::<ir::Param>(), 12);
    assert_eq!(size_of::<ir::Result_>(), 8);
    assert_eq!(size_of::<ir::Pointee>(), 32);
    assert_eq!(size_of::<ir::Static>(), 40);
    assert_eq!(size_of::<ir::Function>(), 448);
    assert_eq!(size_of::<ir::Block>(), 36);
    assert_eq!(size_of::<ir::Terminator>(), 24);
    assert_eq!(size_of::<ir::Inst>(), 72);
    assert_eq!(size_of::<ir::AddressInfo>(), 24);
    assert_eq!(size_of::<ir::CallSite>(), 52);
    assert_eq!(size_of::<ir::Edge>(), 16);
    assert_eq!(size_of::<ir::Step>(), 12);
    assert_eq!(size_of::<ir::SwitchArm>(), 16);
    assert_eq!(size_of::<ir::PlaceTy>(), 8);
    assert_eq!(size_of::<ir::release_recipe::Export>(), 160);
    assert_eq!(size_of::<ir::release_recipe::GrantBinding>(), 112);
    assert_eq!(size_of::<ir::release_recipe::ForeignLeaf>(), 376);
    assert_eq!(size_of::<ir::release_recipe::ContainedImport>(), 168);
    assert_eq!(size_of::<ir::normal::EntryParameter>(), 96);
    assert_eq!(size_of::<Option<ir::normal::FunctionAnnex>>(), 144);
    fixture_source(&Fixture::leaf(), "tests/inventory", "");
}

pub(super) fn repeated_annex() {
    let mut fixture = Fixture::leaf();
    let mut pair = fixture.recipe.bodies[0];
    // Two body rows, one shared annex. The first limit is the reference
    // count even when the candidate fits the distinct object count.
    pair.body = fixture.object(ObjectKind::Body, b"second".to_vec());
    fixture.recipe.bodies.push(pair);
    fixture.recipe.bodies.sort_by_key(|row| row.body.hash);
    let mut locals = Fixture::new("entry");
    let pair = locals.body(
        "entry",
        "()",
        "",
        "v0: u64 = const 12345678\nv1: u64 = const 87654321\nreturn",
    );
    let good = &locals.objects[&ObjectKey {
        kind: ObjectKind::Body,
        hash: pair.body.hash,
    }];
    let mut changed = good.clone();
    // Both results are defined once and both remain in range. Only the
    // canonical numbering of the two unused results has changed.
    for (bits, new_id) in [(12345678u64, 1u8), (87654321, 0)] {
        let start = changed
            .windows(8)
            .position(|w| w == bits.to_le_bytes())
            .unwrap();
        assert_eq!(changed[start - 1], 1 - new_id);
        changed[start - 1] = new_id;
    }
    let fresh = ObjectKind::Body.hash(&changed).0;
    let original = bytes_literal(good);
    let reordered = bytes_literal(&changed);
    fixture_source(
        &fixture,
        "tests/references",
        &format!(
            r#"
fn canonical() -> Bytes {{ {original} }}
fn reordered() -> Bytes {{ {reordered} }}
fn updated_hash() -> Inline[u8, 32] {{ {fresh:?} }}
"#
        ),
    );
}

pub(super) fn debit_limits() {
    use hirsel_core_ir::{StaticValue, static_data};
    let value = StaticValue::Fields {
        case: Some(5),
        fields: vec![StaticValue::Bits(42), StaticValue::Bytes(b"abc".to_vec())],
    };
    let fixture = Fixture::leaf();
    let bytes = static_data::encode_value_object(ContentHash([7; 32]), &value);
    let raw = bytes_literal(&bytes);
    let width = size_of::<StaticValue>();
    let mut typed = Fixture::new("entry");
    let module = hirsel_core_ir::text::parse(
        r#"core v1
type t0 = own "app@1/main/Inner" { x: u64 }
type t1 = own "app@1/main/Outer" { inner: t0 }
sig g0 = () -> ()
inst n0 = app@1/main/entry [t1] []
fn f0 = n0 g0 {
b0:
  return
}"#,
    )
    .unwrap();
    let pair = typed.module_body("entry", module, vec![]);
    let encoded = &typed.objects[&ObjectKey {
        kind: ObjectKind::Body,
        hash: pair.body.hash,
    }];
    let typed_body = bytes_literal(encoded);
    let mut altered = encoded.clone();
    // The last instance carries one closure digest, one type argument,
    // and is followed by the single function table. Find that digest via
    // the layout writer, independently of admission.
    let marker = b"app@1/main/entry";
    let at = altered
        .windows(marker.len())
        .position(|w| w == marker)
        .unwrap()
        + marker.len();
    assert_eq!(&altered[at..at + 2], &[0, 1]);
    altered[at + 2] ^= 1;
    let wrong_closure = bytes_literal(&altered);
    fixture_source(
        &fixture,
        "tests/debits",
        &format!(
            r#"
fn value_width() -> u64 {{ {width} }}
fn raw_value() -> Bytes {{ {raw} }}
fn typed_body() -> Bytes {{ {typed_body} }}
fn wrong_closure() -> Bytes {{ {wrong_closure} }}
"#
        ),
    );
}

pub(super) fn prepared(fixture: &Fixture) {
    let pin = fixture.recipe.prepared[0].0;
    fixture_source(
        fixture,
        "tests/prepared",
        &format!("fn pin() -> Inline[u8, 32] {{ {pin:?} }}"),
    );
}

pub(super) fn foreign_rows(recipe: &Recipe) {
    let mut fixture = Fixture::new("entry");
    fixture.recipe = recipe.clone();
    fixture_source(&fixture, "tests/foreign_rows", "");
}

pub(super) fn packed_inline() {
    use hirsel_core_ir::address::{Group, Member};
    use hirsel_core_ir::release_recipe::InlineGroup;
    let mut fixture = Fixture::packed_call();
    let pack = fixture.recipe.packs[0];
    fixture
        .objects
        .retain(|key, _| key.kind == ObjectKind::Body && key.hash == pack.hash);
    let mut group = Group {
        members: vec![Member {
            body: fixture.recipe.bodies[0].body.hash,
            slots: vec![Binding::Builtin(123)],
        }],
    };
    let mut singles = Vec::new();
    for pair in &fixture.recipe.bodies {
        group.members[0].body = pair.body.hash;
        let hash = Group::hash(&group.encode());
        singles.push(InlineGroup::from_group(hash, &group).unwrap());
    }
    singles.sort_by_key(|row| row.hash);
    fixture.recipe.groups.clear();
    fixture.recipe.inline_groups = singles;
    fixture_source(&fixture, "tests/packed_inline", "");
}
