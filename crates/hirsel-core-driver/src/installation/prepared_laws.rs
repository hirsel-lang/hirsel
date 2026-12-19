use super::*;
use crate::code_admission::{
    AdmissionError, NativeSemantics, ObjectKey, ObjectKind, admit_local_installed,
};
use crate::prelude::*;
use crate::test_fixtures::admission::{Fixture, TARGET, limits};
use hirsel_code_admission::code_store::CodeStore;
use hirsel_code_admission::prepared::Supplier;
use hirsel_compiler_id::IDENTITY as COMPILER;
use hirsel_core_ir::release_recipe::BodyRef;

/// The package every admission fixture body is defined in.
pub(super) fn app_supply(toolchain: bool) -> Supplier {
    Supplier {
        package: crate::test_fixtures::admission::identity("app")
            .definition
            .0
            .package
            .clone(),
        toolchain,
    }
}

pub(super) const UNBOUND: Bound<'static> = Bound {
    values: &[],
    hashes: &[],
};

pub(super) fn verify(
    library: &mut PreparedLibrary,
    fixture: &Fixture,
    pair: &BodyRef,
    bound: Bound<'_>,
) {
    let object = |kind, hash| fixture.objects[&ObjectKey { kind, hash }].clone();
    library
        .verify_unit(
            &std::sync::Arc::from(object(ObjectKind::Body, pair.body.hash).as_slice()),
            object(ObjectKind::Annex, pair.annex.hash),
            bound,
        )
        .unwrap();
}

fn prepared_reader(
    root: &Path,
    digest: ContentHash,
    image: ContentHash,
    published: &[u8],
) -> impl Fn() -> u64 {
    use hirsel_core_eval as eval;
    let worker = root.join("bin/hirsel");
    std::fs::create_dir(worker.parent().unwrap()).unwrap();
    std::fs::write(&worker, []).unwrap();
    let grant = hirsel_compiler::grant::Designation::new(
        worker,
        hirsel_compiler::GrantSettings::read(None, &[], 2 << 30).unwrap(),
    );
    let provider: eval::CompilerGrant = std::sync::Arc::new(move |op, input, _, _| {
        assert_eq!(op, hirsel_core_ir::HostOp::CheckLibrary);
        grant.check(input)
    });
    let compiler = COMPILER.0;
    let exact = published.len() + 7;
    let short = exact - 1;
    let missing = io::Error::from_raw_os_error(libc::ENOENT).to_string();
    let bytes = published
        .iter()
        .map(|b| format!("\\x{b:02x}"))
        .collect::<String>();
    let source = format!(
        r#"
fn read(c: Compiler) -> u64 waits {{
    let data = match compiler.prepared_index(c, "{compiler}", "{TARGET}", "{digest}", 7, {exact}) {{
        Ok(take data) => take data,
        Error(PreparedDigest) => return 1,
        Error(PreparedLayout) => return 2,
        Error(PreparedIo(message)) => return if message == {missing:?} {{ 3 }} else {{ 99 }},
        Error(_) => return 4,
    }}
    if data != b"{bytes}" {{ return 5 }}
    let Error(PreparedBytes(used: {exact}, limit: {short})) =
        compiler.prepared_index(c, "{compiler}", "{TARGET}", "{digest}", 7, {short}) else {{ return 6 }}
    let Error(PreparedDigest) =
        compiler.prepared_index(c, "{image}", "{TARGET}", "{digest}", 7, {exact}) else {{ return 7 }}
    let Error(PreparedDigest) =
        compiler.prepared_index(c, "{compiler}", "other", "{digest}", 7, {exact}) else {{ return 8 }}
    let Error(PreparedDigest) =
        compiler.prepared_index(c, "{compiler}", "{TARGET}", "{image}", 7, {exact}) else {{ return 9 }}
    0
}}
"#
    );
    let mut request = crate::tests::request(&source, root);
    let core = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../core/core");
    request.inputs.packages[0]
        .dependencies
        .push(crate::package("core"));
    request
        .inputs
        .packages
        .push(crate::PackageManifest::directory(&core, crate::package("core"), true).unwrap());
    let product = crate::Driver::new(COMPILER)
        .check(request, &mut Meter::new(false))
        .unwrap();
    assert!(
        product.accepted(),
        "{:?} {:?}",
        product.diagnostics,
        product.incomplete
    );
    let entry = hirsel_core_ir::Identity::plain(
        hirsel_core_ids::DefPath::from_full("app@1/main/read").unwrap(),
    );
    let units = product
        .units([entry.clone()], crate::InstanceLimit::fixed(65536))
        .unwrap();
    let (module, function) = units.joined(&entry).unwrap();
    move || {
        let (report, _) = eval::run_entry_with_grants(
            std::borrow::Cow::Borrowed(&module),
            function,
            &[0],
            16 << 20,
            eval::Nans::Canonical,
            None,
            10_000_000,
            &Default::default(),
            false,
            &[],
            None,
            None,
            None,
            eval::EntryGrants {
                compiler: Some(provider.clone()),
                ..Default::default()
            },
        );
        let eval::Outcome::Returned(values) = report.outcome else {
            panic!("{:?}", report.outcome)
        };
        values[0]
    }
}

#[test]
fn installed_record_checks_the_selected_digest_and_body() {
    let prefix = tempfile::tempdir().unwrap();
    let mut fixture = Fixture::leaf();
    let code = CodeStore::new(prefix.path().join("code"));
    for (key, bytes) in &fixture.objects {
        code.put(key.kind, bytes).unwrap();
    }
    let body = fixture.recipe.bodies[0].body;
    let key = ObjectKey {
        kind: ObjectKind::Body,
        hash: body.hash,
    };
    let annex = ObjectKey {
        kind: ObjectKind::Annex,
        hash: fixture.recipe.bodies[0].annex.hash,
    };
    let image = ContentHash::of_bytes(b"checked image");
    let mut record = PreparedLibrary::new(COMPILER.0, image, TARGET, vec![app_supply(false)]);
    verify(&mut record, &fixture, &fixture.recipe.bodies[0], UNBOUND);
    let digest = record.publish(prefix.path()).unwrap();
    let mut registration = Registration::default();
    registration.select(
        TARGET,
        PreparedSelection {
            directory: PathBuf::from("checked"),
            image,
            record: digest,
        },
    );
    registration.write(prefix.path()).unwrap();
    let path = prefix
        .path()
        .join("core-packages/prepared")
        .join(digest.to_string());
    let published = std::fs::read(&path).unwrap();
    let read = prepared_reader(prefix.path(), digest, image, &published);
    assert_eq!(read(), 0);
    let mut wrong_image = Registration::read(prefix.path()).unwrap().unwrap();
    wrong_image.prepared.get_mut(TARGET).unwrap()[0].image = digest;
    wrong_image.write(prefix.path()).unwrap();
    assert_eq!(read(), 2);
    let mut restored = Registration::read(prefix.path()).unwrap().unwrap();
    restored.prepared.get_mut(TARGET).unwrap()[0].image = image;
    restored.write(prefix.path()).unwrap();
    assert_eq!(read(), 0);
    let installed = Installed::at(prefix.path()).unwrap().unwrap();
    assert_eq!(installed.prepared_digest(TARGET, image), Some(digest));
    assert_eq!(
        installed.prepared_digest(TARGET, ContentHash::of_bytes(b"other image")),
        None
    );
    let library = installed
        .prepared_coverage(COMPILER, TARGET, digest)
        .unwrap();
    let pair = fixture.recipe.bodies[0];
    let mut moved = pair;
    moved.annex.hash.0[0] ^= 1;
    let mut longer = pair;
    longer.body.len += 1;
    let mut longer_annex = pair;
    longer_annex.annex.len += 1;
    let inputs = [moved, longer, longer_annex, pair];
    assert_eq!(
        library.libraries[0]
            .covered_pairs(inputs.iter())
            .collect::<Vec<_>>(),
        [body.hash],
    );
    let admit = |recipe: &hirsel_core_ir::release_recipe::Recipe| {
        let bytes = recipe.encode();
        let root = code.put(ObjectKind::Recipe, &bytes).unwrap().hash;
        let verified = admit_local_installed(
            COMPILER,
            &code,
            root,
            &limits(),
            &NativeSemantics,
            &installed,
        )?;
        assert_eq!(verified.recipe_bytes(), bytes);
        assert_eq!(verified.root(), root);
        Ok::<_, AdmissionError>(())
    };
    fixture.recipe.prepared = vec![digest];
    admit(&fixture.recipe).unwrap();
    let group = ObjectKey {
        kind: ObjectKind::Group,
        hash: fixture.recipe.groups[0].hash,
    };
    crate::code_admission::code_store::assert_installed_delta(
        &fixture,
        &installed,
        &[key, group, annex],
    );
    fixture.recipe.prepared[0].0[0] ^= 1;
    assert!(matches!(
        admit(&fixture.recipe),
        Err(AdmissionError::Binding("prepared library digest"))
    ));
    fixture.recipe.prepared[0] = digest;
    let budget = hirsel_core_ir::decode::DecodeBudget::new(hirsel_core_ir::decode::DecodeLimits {
        bytes: 63,
        members: usize::MAX,
        slots: usize::MAX,
        depth: usize::MAX,
        deadline: None,
    });
    assert!(matches!(
        installed.prepared_objects(COMPILER, TARGET, digest, &budget.debit()),
        Err(AdmissionError::Limit(
            crate::code_admission::Limit::DecodeBytes,
            _
        ))
    ));
    fixture.recipe.bodies[0].body.hash.0[0] ^= 1;
    assert!(matches!(
        admit(&fixture.recipe),
        Err(AdmissionError::Binding("unused prepared library"))
    ));
    fixture.recipe.bodies[0].body = body;
    std::fs::remove_file(&path).unwrap();
    assert_eq!(read(), 3);
    fixture.recipe.prepared[0].0[0] ^= 1;
    assert!(matches!(
        admit(&fixture.recipe),
        Err(AdmissionError::Binding("prepared library digest"))
    ));
    fixture.recipe.prepared[0] = digest;
    let mut damaged = digest.0.to_vec();
    damaged.resize(132, 0);
    std::fs::write(&path, damaged).unwrap();
    assert_eq!(read(), 1);
    assert!(matches!(
        admit(&fixture.recipe),
        Err(AdmissionError::Binding("prepared library digest"))
    ));
}

#[test]
fn installed_group_refuses_rebinding_even_when_all_bodies_are_installed() {
    use hirsel_core_ir::address::Binding;

    let dir = tempfile::tempdir().unwrap();
    let mut fixture = Fixture::new("f");
    let uses = |name: &str| format!("inst n1 = app@1/main/{name} [] []\nfn f1 = n1 g0 extern\n");
    let f = fixture.body("f", "()", &uses("g"), "step\ncall f1 g0 ()\nreturn");
    let h = fixture.body("h", "()", "", "return");
    let leaf = fixture.group(&[(h, vec![])], 0);
    let second = "inst n2 = app@1/main/h [] []\nfn f2 = n2 g0 extern\n";
    let g = fixture.body(
        "g",
        "()",
        &(uses("f") + second),
        "step\ncall f1 g0 ()\ncall f2 g0 ()\nreturn",
    );
    fixture.recipe.exports[0].address = fixture.group(
        &[
            (f, vec![Binding::Internal(1)]),
            (g, vec![Binding::Internal(0), Binding::External(leaf)]),
        ],
        0,
    );
    let image = ContentHash::of_bytes(b"checked mutually recursive definitions");
    let mut library = PreparedLibrary::new(COMPILER.0, image, TARGET, vec![app_supply(false)]);
    let mut imported = Vec::new();
    for pair in &fixture.recipe.bodies {
        let body = ObjectKey {
            kind: ObjectKind::Body,
            hash: pair.body.hash,
        };
        let annex = ObjectKey {
            kind: ObjectKind::Annex,
            hash: pair.annex.hash,
        };
        verify(&mut library, &fixture, pair, UNBOUND);
        imported.extend([body, annex]);
    }
    let digest = library.publish(dir.path()).unwrap();
    let mut registration = Registration::default();
    registration.select(
        TARGET,
        PreparedSelection {
            directory: PathBuf::from("checked"),
            image,
            record: digest,
        },
    );
    registration.write(dir.path()).unwrap();
    let installed = Installed::at(dir.path()).unwrap().unwrap();
    fixture.recipe.prepared.push(digest);
    imported.extend(fixture.recipe.groups.iter().map(|row| ObjectKey {
        kind: ObjectKind::Group,
        hash: row.hash,
    }));
    crate::code_admission::code_store::assert_installed_delta(&fixture, &installed, &imported);

    let code = CodeStore::new(dir.path().join("sender"));
    for (key, bytes) in &fixture.objects {
        code.put(key.kind, bytes).unwrap();
    }
    let mut substituted = fixture.recipe.clone();
    substituted
        .bodies
        .iter_mut()
        .find(|pair| pair.body.hash == f.body.hash)
        .unwrap()
        .annex = h.annex;
    let forged = code
        .put(ObjectKind::Recipe, &substituted.encode())
        .unwrap()
        .hash;
    assert!(matches!(
        admit_local_installed(
            COMPILER,
            &code,
            forged,
            &limits(),
            &NativeSemantics,
            &installed,
        ),
        Err(AdmissionError::Malformed("annex does not match body"))
    ));
    let root = code
        .put(ObjectKind::Recipe, &fixture.recipe.encode())
        .unwrap()
        .hash;
    let denied = crate::code_admission::code_store::TestSemantics {
        version: 0,
        disabled: Some(crate::code_admission::EngineTag::Terminator(
            hirsel_core_ir::normal::terminator_tag(&hirsel_core_ir::Terminator::Return(
                hirsel_core_ir::PoolRange::EMPTY,
            )),
        )),
    };
    assert!(matches!(
        admit_local_installed(COMPILER, &code, root, &limits(), &denied, &installed),
        Err(AdmissionError::Unsupported("engine operation tag"))
    ));
    let mut missing = fixture.recipe.clone();
    let child = missing
        .groups
        .iter()
        .position(|g| hirsel_core_ir::address::Group::member_address(g.hash, 0) == leaf)
        .unwrap();
    let omitted = missing.groups.remove(child);
    let root = code
        .put(ObjectKind::Recipe, &missing.encode())
        .unwrap()
        .hash;
    assert!(
        matches!(admit_local_installed(COMPILER, &code, root, &limits(), &NativeSemantics, &installed), Err(AdmissionError::Missing(h)) if h == omitted.hash)
    );

    fixture
        .recipe
        .groups
        .retain(|g| hirsel_core_ir::address::Group::member_address(g.hash, 0) == leaf);
    fixture.recipe.exports[0].address = fixture.group(
        &[
            (f, vec![Binding::Internal(0)]),
            (g, vec![Binding::Internal(0), Binding::External(leaf)]),
        ],
        0,
    );
    for (key, bytes) in &fixture.objects {
        if key.kind == ObjectKind::Group {
            code.put(key.kind, bytes).unwrap();
        }
    }
    let root = code
        .put(ObjectKind::Recipe, &fixture.recipe.encode())
        .unwrap()
        .hash;
    assert!(matches!(
        admit_local_installed(
            COMPILER,
            &code,
            root,
            &limits(),
            &NativeSemantics,
            &installed,
        ),
        Err(AdmissionError::Binding(
            "slot identity differs from its bound member"
        ))
    ));
}

#[test]
fn multiple_prepared_libraries_cover_disjoint_packages_and_refuse_unused_or_tampered() {
    use hirsel_core_ir::address::Binding;

    let prefix = tempfile::tempdir().unwrap();
    let mut fixture = Fixture::new("entry");
    let helper = fixture.body("helper", "()", "", "return");
    let helper_addr = fixture.group(&[(helper, vec![])], 0);
    let entry = fixture.body(
        "entry",
        "()",
        "inst n1 = app@1/main/helper [] []\nfn f1 = n1 g0 extern\n",
        "step\ncall f1 g0 ()\nreturn",
    );
    fixture.recipe.exports[0].address =
        fixture.group(&[(entry, vec![Binding::External(helper_addr)])], 0);

    let mut unused_fixture = Fixture::new("unused");
    let unused_body = unused_fixture.body("unused", "()", "", "return");

    let publish_one = |label: &[u8], f: &Fixture, pair: hirsel_core_ir::release_recipe::BodyRef| {
        let image = ContentHash::of_bytes(label);
        let mut record = PreparedLibrary::new(COMPILER.0, image, TARGET, vec![app_supply(false)]);
        verify(&mut record, f, &pair, UNBOUND);
        let digest = record.publish(prefix.path()).unwrap();
        (image, digest)
    };

    let (img_entry, dig_entry) = publish_one(b"pkg-entry", &fixture, entry);
    let (img_helper, dig_helper) = publish_one(b"pkg-helper", &fixture, helper);
    let (img_unused, dig_unused) = publish_one(b"pkg-unused", &unused_fixture, unused_body);

    let mut registration = Registration::default();
    for (dir, image, record) in [
        ("pkg_entry", img_entry, dig_entry),
        ("pkg_helper", img_helper, dig_helper),
        ("pkg_unused", img_unused, dig_unused),
    ] {
        registration.select(
            TARGET,
            PreparedSelection {
                directory: PathBuf::from(dir),
                image,
                record,
            },
        );
    }
    registration.write(prefix.path()).unwrap();
    let installed = Installed::at(prefix.path()).unwrap().unwrap();
    assert_eq!(installed.prepared_digests(TARGET).len(), 3);

    let code = CodeStore::new(prefix.path().join("code"));
    for (key, bytes) in &fixture.objects {
        code.put(key.kind, bytes).unwrap();
    }

    let mut prepared = vec![dig_entry, dig_helper];
    prepared.sort_unstable();
    fixture.recipe.prepared = prepared.clone();

    let admit = |recipe: &hirsel_core_ir::release_recipe::Recipe| {
        let bytes = recipe.encode();
        let root = code.put(ObjectKind::Recipe, &bytes).unwrap().hash;
        admit_local_installed(
            COMPILER,
            &code,
            root,
            &limits(),
            &NativeSemantics,
            &installed,
        )
        .map(|_| ())
    };
    admit(&fixture.recipe).expect("two disjoint prepared libraries admit together");

    let mut covered: Vec<ObjectKey> = fixture
        .recipe
        .bodies
        .iter()
        .flat_map(|pair| {
            [
                ObjectKey {
                    kind: ObjectKind::Body,
                    hash: pair.body.hash,
                },
                ObjectKey {
                    kind: ObjectKind::Annex,
                    hash: pair.annex.hash,
                },
            ]
        })
        .collect();
    covered.extend(
        fixture
            .recipe
            .groups
            .iter()
            .filter(|g| hirsel_core_ir::address::Group::member_address(g.hash, 0) == helper_addr)
            .map(|g| ObjectKey {
                kind: ObjectKind::Group,
                hash: g.hash,
            }),
    );
    crate::code_admission::code_store::assert_installed_delta(&fixture, &installed, &covered);

    let mut with_unused = fixture.recipe.clone();
    with_unused.prepared.push(dig_unused);
    with_unused.prepared.sort_unstable();
    assert!(matches!(
        admit(&with_unused),
        Err(AdmissionError::Binding("unused prepared library"))
    ));

    let mut bad_digest = fixture.recipe.clone();
    bad_digest.prepared[1].0[0] ^= 1;
    bad_digest.prepared.sort_unstable();
    assert!(matches!(
        admit(&bad_digest),
        Err(AdmissionError::Binding("prepared library digest"))
    ));

    let helper_record = prefix
        .path()
        .join("core-packages/prepared")
        .join(dig_helper.to_string());
    let mut damaged = dig_helper.0.to_vec();
    damaged.resize(132, 0);
    std::fs::remove_file(&helper_record).unwrap();
    std::fs::write(&helper_record, damaged).unwrap();
    assert!(matches!(
        admit(&fixture.recipe),
        Err(AdmissionError::Binding("prepared library digest"))
    ));
}

#[test]
fn prepared_selection_matches_sources_without_shipping_the_check_store() {
    use crate::{Driver, Store, tests::library_request};
    let prefix = tempfile::tempdir().unwrap();
    let scratch = tempfile::tempdir().unwrap();
    let source = "pub fn answer() -> u64 { 42 }\n";
    let mut driver = Driver::new(COMPILER);
    let (_, image) = driver
        .produce_image(
            library_request(source, scratch.path()),
            &mut Meter::new(false),
        )
        .unwrap();
    let image = image.unwrap();
    let identity = image.identity;
    let declarations = image.directory().unwrap().declarations;
    assert!(image.store.get(declarations).unwrap().is_some());
    let path = prefix.path().join("inputs");
    image.publish_prepared_inputs(&path).unwrap();
    drop((image, scratch));
    assert!(
        Store::image(&path)
            .unwrap()
            .get(declarations)
            .unwrap()
            .is_none()
    );
    let mut registration = Registration::default();
    registration.select(
        TARGET,
        PreparedSelection {
            directory: "inputs".into(),
            image: identity,
            record: ContentHash::of_bytes(b"prepared"),
        },
    );
    registration.write(prefix.path()).unwrap();
    let install = Installed::at(prefix.path()).unwrap().unwrap();
    for (text, expected) in [
        (source, Some(identity)),
        ("pub fn answer() -> u64 { 43 }\n", None),
    ] {
        let mut request = library_request(text, prefix.path());
        request.capture_sources().unwrap();
        driver
            .select_prepared_library(&install, TARGET, &mut request)
            .unwrap();
        assert_eq!(driver.prepared_image.take(), expected);
    }
    std::fs::remove_dir_all(path).unwrap();
    let mut request = library_request(source, prefix.path());
    assert!(
        driver
            .select_prepared_library(&install, TARGET, &mut request)
            .is_err()
    );
}

fn leaf_library(root: &Path) -> (BodyRef, ContentHash, ContentHash) {
    let mut fixture = Fixture::new("entry");
    let leaf = fixture.body(
        "caller",
        "()",
        "inst n1 = app@1/main/leaf [] []\nfn f1 = n1 g0 extern\n",
        "step\ncall f1 g0 ()\nreturn",
    );
    let image = ContentHash::of_bytes(b"checked image");
    let mut library = PreparedLibrary::new(COMPILER.0, image, TARGET, vec![app_supply(false)]);
    verify(&mut library, &fixture, &leaf, UNBOUND);
    (leaf, image, library.publish(root).unwrap())
}

fn open(path: &Path, digest: ContentHash, image: ContentHash) -> Result<(), AdmissionError> {
    use hirsel_code_admission::prepared::PreparedIndex;
    let budget = hirsel_core_ir::decode::DecodeBudget::fixture();
    PreparedIndex::read(path, COMPILER.0, TARGET, digest, image, &budget.debit()).map(|_| ())
}

#[test]
fn installed_members_charge_exactly_their_recorded_decode_debits() {
    use hirsel_code_admission::prepared::{PreparedEvidence, PreparedIndex};
    use hirsel_core_ir::decode::{DecodeBudget, DecodeLimits, NESTING};
    let prefix = tempfile::tempdir().unwrap();
    let (leaf, image, digest) = leaf_library(prefix.path());
    let fixture = DecodeBudget::fixture();
    let path = hirsel_code_admission::prepared::path(prefix.path(), digest);
    let library =
        PreparedIndex::read(&path, COMPILER.0, TARGET, digest, image, &fixture.debit()).unwrap();
    let libraries = [library];
    let debits = libraries[0].member(&leaf).unwrap().debits;
    assert!(debits.slots > 0 && debits.bytes > 0, "{debits:?}");
    let exact = [
        debits.members as usize,
        debits.slots as usize,
        debits.bytes as usize,
    ];
    let installed = |[members, slots, bytes]: [usize; 3], depth| {
        let budget = DecodeBudget::new(DecodeLimits {
            bytes,
            members,
            slots,
            depth,
            deadline: None,
        });
        PreparedEvidence(&libraries)
            .installed(&leaf, &budget.debit())
            .map(|member| member.is_some())
    };
    assert!(matches!(installed(exact, NESTING), Ok(true)));
    for short in (0..3).filter(|&debit| exact[debit] > 0) {
        let mut limits = exact;
        limits[short] -= 1;
        assert!(
            matches!(installed(limits, NESTING), Err(AdmissionError::Limit(..))),
            "one short of debit {short} is refused"
        );
    }
    assert!(
        matches!(installed(exact, NESTING - 1), Ok(false)),
        "a shallower budget leaves the pair to the body decoder"
    );
}

#[test]
fn malformed_and_earlier_version_records_are_refused() {
    let prefix = tempfile::tempdir().unwrap();
    let (_, image, digest) = leaf_library(prefix.path());
    let path = hirsel_code_admission::prepared::path(prefix.path(), digest);
    let bytes = std::fs::read(&path).unwrap();
    open(&path, digest, image).unwrap();
    let tampered = prefix.path().join("tampered");
    let resealed = |bytes: &[u8]| {
        std::fs::write(&tampered, bytes).unwrap();
        let digest = hirsel_code_admission::prepared::digest(COMPILER.0, TARGET, bytes);
        open(&tampered, digest, image)
    };
    let layout = || Err(AdmissionError::Binding("prepared library layout"));
    let counts = 4 + 32 + 32 + 2 + TARGET.len();
    let mut cases: Vec<(&str, Vec<u8>, Result<(), AdmissionError>)> = Vec::new();
    for version in [5u32, 8] {
        let mut earlier = bytes.clone();
        earlier[..4].copy_from_slice(&version.to_le_bytes());
        cases.push((
            "earlier version",
            earlier,
            Err(AdmissionError::Unsupported("prepared library version")),
        ));
    }
    let mut longer = bytes.clone();
    longer.push(0);
    cases.push(("trailing byte", longer, layout()));
    cases.push(("truncated", bytes[..bytes.len() - 1].to_vec(), layout()));
    let mut members = bytes.clone();
    members[counts + 4..counts + 8].copy_from_slice(&u32::MAX.to_le_bytes());
    cases.push(("member count", members, layout()));
    let mut annexes = bytes.clone();
    annexes[counts + 8..counts + 12].copy_from_slice(&2u32.to_le_bytes());
    cases.push(("annex count", annexes, layout()));
    let mut other = bytes.clone();
    other[4] ^= 1;
    cases.push(("other image", other, layout()));
    for (name, bytes, expected) in cases {
        let actual = resealed(&bytes);
        assert_eq!(
            format!("{actual:?}"),
            format!("{expected:?}"),
            "{name} record"
        );
    }
    let earlier_digest = ContentHash::of_parts(
        "hirsel.prepared-library.v5",
        [COMPILER.0.0.as_slice(), TARGET.as_bytes(), bytes.as_slice()],
    );
    assert!(matches!(
        open(&path, earlier_digest, image),
        Err(AdmissionError::Binding("prepared library digest"))
    ));
}
