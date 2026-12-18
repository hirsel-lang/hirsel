// Exercise the Hirsel readers with real writer output. No receipt or expected
// result is obtained from the Rust admission path.
pub(super) mod adapter_laws;
mod archive_laws;
pub(super) mod builtin_laws;
pub(super) mod callback_laws;
pub(super) mod launch_laws;
pub(super) mod precedence_laws;
mod shortcut_laws;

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

pub(in crate::code_admission) fn law_module(
    source: &str,
    laws: &[&str],
) -> (hirsel_core_ir::Module, hirsel_core_ir::FuncId) {
    use crate::{CheckRequest, Driver, Meter, package};
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = tempfile::tempdir().unwrap();
    let mut req = CheckRequest::libraries(&root.join("core"), &dir.path().join("store")).unwrap();
    let mut app = crate::tests::request(source, dir.path())
        .inputs
        .packages
        .remove(0);
    let compiler = root.join("compiler");
    for (name, deps, modules) in [
        ("source", vec!["core"], vec![("hirsel-source/lex", "lex")]),
        (
            "reader",
            vec!["core", "std", "source"],
            vec![
                ("hirsel-read-source/content", "content"),
                ("hirsel-read-source/archive", "package_archive"),
            ],
        ),
    ] {
        req.inputs.packages.push(crate::PackageManifest {
            package: package(name),
            dependencies: deps.into_iter().map(package).collect(),
            sources: modules
                .into_iter()
                .map(|(file, module)| {
                    hirsel_core_resolve::ModuleSource::disk(
                        compiler.join(format!("{file}.hirsel")),
                        vec![module.into()],
                        false,
                    )
                })
                .collect(),
            comptime: Default::default(),
            namespace: None,
            toolchain: false,
        });
    }
    app.dependencies = vec![package("core"), package("std"), package("reader")];
    let path = root.join("compiler/hirsel-code-admission");
    let mut files: Vec<_> = fs::read_dir(&path)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|file| file.extension().is_some_and(|s| s == "hirsel"))
        .collect();
    files.sort();
    files.extend(laws.iter().map(|law| path.join(format!("{law}.hirsel"))));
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
    // Libtest already runs several independent verifiers. Do not start a
    // machine-wide specialization pool for each one under the shared guard.
    let units = hirsel_guard::with_one_job(|| {
        product.units([entry.clone()], crate::InstanceLimit::fixed(65536))
    })
    .unwrap();
    drop(product);
    units.joined(&entry).unwrap()
}

fn law_output(source: &str, laws: &[&str]) -> Vec<u8> {
    let (module, entry) = law_module(source, laws);
    let report = hirsel_core_eval::run_stdio(&module, entry, &[0], 32 << 20, &[], None);
    assert!(
        matches!(&report.outcome, hirsel_core_eval::Outcome::Returned(v) if v.as_slice() == [0]),
        "{laws:?}: {:?}",
        report.outcome
    );
    report.stdout
}

// Hirsel supplies the fixture inputs and exact expected result in the last
// column. Freeze both dimensions and the refusal count on the oracle side.
fn examples<const N: usize, const M: usize>(law: &str, refused: usize) -> [[String; M]; N] {
    let output = law_output("", &["tests/body", "tests/publication_examples", law]);
    let text = String::from_utf8(output).unwrap();
    let mut fields = text.split_terminator('\0');
    let cases: [[String; M]; N] =
        std::array::from_fn(|_| std::array::from_fn(|_| fields.next().unwrap().to_owned()));
    assert_eq!(fields.next(), None);
    assert_eq!(
        cases.iter().filter(|row| !row[M - 1].is_empty()).count(),
        refused
    );
    cases
}

fn check_export(harness: &Harness, fixture: &Fixture, law: &str, expected: &str) {
    match (law, harness.admit(fixture).err()) {
        (_, None) => assert_eq!(expected, ""),
        ("tests/builtin", Some(AdmissionError::Unsupported(why))) => assert_eq!(why, expected),
        ("tests/unmasked", Some(AdmissionError::InvalidCoreIr(why))) => assert_eq!(why, expected),
        (
            "tests/binding" | "tests/adapter" | "tests/callback",
            Some(AdmissionError::Binding(why)),
        ) => assert_eq!(why, expected),
        (_, error) => panic!("{law}: unexpected refusal {error:?}"),
    }
    fixture_source(
        fixture,
        law,
        &format!("fn expected() -> String {{ {expected:?} }}"),
    );
}

fn evaluate(source: &str, law: &str, grant: Option<hirsel_core_eval::CompilerGrant>) {
    let (module, function) = law_module(source, &[law]);
    let report = if let Some(grant) = grant {
        hirsel_core_eval::run_entry_with_grants(
            std::borrow::Cow::Borrowed(&module),
            function,
            &[0],
            32 << 20,
            hirsel_core_eval::Nans::Canonical,
            None,
            10_000_000,
            &Default::default(),
            false,
            &[],
            None,
            None,
            None,
            hirsel_core_eval::EntryGrants {
                compiler: Some(grant),
                ..Default::default()
            },
        )
        .0
    } else {
        hirsel_core_eval::run(&module, function, &[], 32 << 20)
    };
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
    fixture_with_grant(fixture, law, extra, None);
}

fn fixture_with_grant(
    fixture: &Fixture,
    law: &str,
    extra: &str,
    grant: Option<hirsel_core_eval::CompilerGrant>,
) {
    evaluate(&fixture_code(fixture, law, extra), law, grant);
}

fn fixture_code(fixture: &Fixture, law: &str, extra: &str) -> String {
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
    format!(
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
    )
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
    shortcut_laws::check();
    use hirsel_code_admission::prepared as index;
    use hirsel_core_ir::normal::{MemberAbi, SlotContract};
    use hirsel_pkg::installed::registration::{PreparedSelection, Registration};

    // Write an installation directly from a known row. Neither the Rust
    // verifier nor a candidate-supplied record determines the expected result.
    let prefix = tempfile::tempdir().unwrap();
    let worker = prefix.path().join("bin/hirsel");
    fs::create_dir(worker.parent().unwrap()).unwrap();
    fs::write(&worker, []).unwrap();
    let grant = hirsel_compiler::grant::Designation::new(
        worker,
        hirsel_compiler::GrantSettings::read(None, &[], 2 << 30).unwrap(),
    );
    let provider: hirsel_core_eval::CompilerGrant = std::sync::Arc::new(move |op, input, _, _| {
        assert_eq!(op, hirsel_core_ir::HostOp::CheckLibrary);
        grant.check(input)
    });
    let compiler = COMPILER.0;
    let pair = &fixture.recipe.bodies[0];
    let group = fixture.recipe.groups[0];
    let package = hirsel_core_ids::PackageId::v1("app");
    let signature = ContentHash([53; 32]);
    let abi = MemberAbi {
        identity: identity("entry"),
        signature,
        slots: vec![SlotContract {
            identity: identity("call"),
            signature: Some(signature),
            func: Some(hirsel_core_ir::FuncId(1)),
        }],
        pack_export: false,
        has_pack_exports: false,
        function_count: 2,
        has_error_desc: false,
        export_decl: None,
    };
    let member = index::Member {
        has_entry_params: false,
        descriptors: vec![index::Edge::Slot(0)],
        layout: signature,
        drops: vec![index::Edge::Local(pair.body.hash)],
        sources: vec!["main.hirsel".into()],
        sites: signature,
        requirements: vec![7],
        metering: signature,
        debits: index::Debits {
            members: 3,
            slots: 4,
            bytes: 1024,
            depth: 6,
        },
        convention: signature,
        summary: hirsel_core_ir::step_contexts::Summary { launches: true },
        constants: vec![index::Constant {
            path: identity("data").definition,
            closure: Some(signature),
            value: signature,
            object: signature,
            object_len: 7,
        }],
        bindings: Some(vec![index::Bound::Value(0)]),
        abi: abi.encode(),
    };
    let mut registration = Registration::default();
    let mut install = |key, record, body, edit: fn(&mut Vec<u8>)| {
        let image = ContentHash([key; 32]);
        let mut raw = index::encode(
            image,
            compiler,
            TARGET,
            &[index::Supplier {
                package: package.clone(),
                toolchain: false,
            }],
            vec![index::MemberRow {
                body,
                body_len: pair.body.len,
                annex: pair.annex.hash,
                annex_len: pair.annex.len,
                supplier: Some(&package),
                record,
            }],
            vec![index::GroupRow {
                hash: group.hash,
                len: group.len,
                members: vec![body],
                projection: vec![group.hash],
            }],
        )
        .unwrap();
        edit(&mut raw);
        let digest = index::digest(compiler, TARGET, &raw);
        let path = index::path(prefix.path(), digest);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, &raw).unwrap();
        registration.select(
            TARGET,
            PreparedSelection {
                directory: PathBuf::from(format!("checked-{key}")),
                image,
                record: digest,
            },
        );
        (digest.0, raw.len())
    };
    let (good, len) = install(1, member.clone(), pair.body.hash, |_| {});
    let (unused, _) = install(2, member.clone(), ContentHash([83; 32]), |_| {});
    let mut bad = member.clone();
    bad.bindings = Some(vec![index::Bound::Value(1)]);
    let (bad_bound, _) = install(3, bad, pair.body.hash, |_| {});
    let mut malformed = member.clone();
    malformed.abi.push(0);
    let (bad_abi, _) = install(4, malformed, pair.body.hash, |_| {});
    // Authenticate each mutation with its own registration, so the
    // grant's provenance check cannot mask a bad directory or ordinal.
    let (offset, _) = install(6, member.clone(), pair.body.hash, |raw| {
        let start = 70 + TARGET.len() + 16 + 3 * 32 + 8 + 24;
        assert_eq!(&raw[start..start + 8], &[0; 8]);
        raw[start] = 1;
    });
    let (ordinal, _) = install(7, member.clone(), pair.body.hash, |raw| {
        let last = raw.len() - 4;
        assert_eq!(&raw[last..], &[0; 4]);
        raw[last] = 1;
    });
    let (trailing, _) = install(8, member.clone(), pair.body.hash, |raw| raw.push(0));
    let (obsolete, _) = install(9, member.clone(), pair.body.hash, |raw| raw[0] = 8);
    let mut entry = member;
    entry.has_entry_params = true;
    let (params, _) = install(5, entry, pair.body.hash, |_| {});
    registration.write(prefix.path()).unwrap();
    let pin = fixture.recipe.prepared[0].0;
    let index_size = size_of::<index::PreparedIndex>();
    let member_size = size_of::<index::Member>();
    let supplier_size = size_of::<index::Supplier>();
    let slot_size = size_of::<SlotContract>();
    fixture_with_grant(
        fixture,
        "tests/prepared",
        &format!(
            r#"
fn pin() -> Inline[u8, 32] {{ {pin:?} }}
fn compiler_pin() -> String {{ "{compiler}" }}
fn good() -> Inline[u8, 32] {{ {good:?} }}
fn unused() -> Inline[u8, 32] {{ {unused:?} }}
fn bad_bound() -> Inline[u8, 32] {{ {bad_bound:?} }}
fn bad_abi() -> Inline[u8, 32] {{ {bad_abi:?} }}
fn params() -> Inline[u8, 32] {{ {params:?} }}
fn offset_pin() -> Inline[u8, 32] {{ {offset:?} }}
fn ordinal_pin() -> Inline[u8, 32] {{ {ordinal:?} }}
fn trailing_pin() -> Inline[u8, 32] {{ {trailing:?} }}
fn obsolete_pin() -> Inline[u8, 32] {{ {obsolete:?} }}
fn index_cost() -> u64 {{ {index_size} }}
fn record_cost() -> u64 {{ {len} }}
fn supplier_cost() -> u64 {{ {supplier_size} }}
fn member_cost() -> u64 {{ {member_size} }}
fn slot_cost() -> u64 {{ {slot_size} }}
"#
        ),
        Some(provider),
    );
}

pub(super) fn check_binding(fixture: &Fixture, expected: &str) {
    fixture_source(
        fixture,
        "tests/binding",
        &format!("fn expected() -> String {{ {expected:?} }}"),
    );
}

pub(super) fn wrong_foreign_abi(fixture: &Fixture) {
    fixture_source(fixture, "tests/foreign_abi", "");
}

pub(super) fn foreign_rows(recipe: &Recipe) {
    let mut fixture = Fixture::new("entry");
    fixture.recipe = recipe.clone();
    fixture.object(ObjectKind::ForeignArchive, b"abc".to_vec());
    archive_laws::cases(&fixture);
}

pub(super) fn packed_inline() {
    use hirsel_core_ir::address::{Group, Member};
    use hirsel_core_ir::release_recipe::InlineGroup;
    let mut fixture = Fixture::packed_call();
    let pack = fixture.recipe.packs[0];
    fixture.objects.retain(|key, _| {
        key.kind == ObjectKind::Group || (key.kind == ObjectKind::Body && key.hash == pack.hash)
    });
    fixture_source(&fixture, "tests/packed_walk", "");
    fixture
        .objects
        .retain(|key, _| key.kind == ObjectKind::Body);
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

pub(super) fn reachability(fixture: &Fixture, surplus: ContentHash) {
    fixture_source(
        fixture,
        "tests/reachability",
        &format!("fn surplus() -> Inline[u8, 32] {{ {:?} }}", surplus.0),
    );
}

pub(super) fn factory(fixture: &Fixture, publish: bool) {
    fixture_source(
        fixture,
        "tests/exports",
        &format!("fn publishing() -> bool {{ {publish} }}"),
    );
}

pub(super) fn constant_slot(fixture: &Fixture, mismatch: bool) {
    fixture_source(
        fixture,
        "tests/values",
        &format!("fn wrong_claim() -> bool {{ {mismatch} }}"),
    );
}
