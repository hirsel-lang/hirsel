use super::*;
use crate::code_admission::packed::compress_pack;
use crate::test_fixtures::admission::{Fixture, TARGET, limits};
use hirsel_core_ir::address::Binding;
use hirsel_core_ir::normal::PackedClosureBuilder;
use hirsel_core_ir::release_recipe::BodyRef;

fn scoped_release(dir: &Path, fixed: bool) -> VerifiedRelease {
    let core = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../core");
    let entry = DefPath::from_full("runner@1/runner/dev_fixture").unwrap();
    let mut request = CheckRequest::program(&core.join("programs/runner"), &core, dir).unwrap();
    request.entry = Some(entry.clone());
    let runner = request
        .inputs
        .packages
        .iter_mut()
        .find(|p| p.package == entry.0.package)
        .unwrap();
    let mut file = core.join("../crates/hirsel-cli/src/testdata/dev_place.hirsel");
    if fixed {
        let source = std::fs::read_to_string(&file).unwrap();
        let frozen = source.replace(
            r#"HasArg("inspect-held", dev_fixture_closed(false), dev_fixture_closed(true))"#,
            "Fixed(dev_fixture_closed(true))",
        );
        assert_ne!(source, frozen);
        file = dir.join("dev_place.hirsel");
        std::fs::write(&file, frozen).unwrap();
    }
    runner.sources.push(hirsel_core_resolve::ModuleSource::disk(
        file,
        vec!["runner".into()],
        false,
    ));
    let compiler = hirsel_compiler_id::IDENTITY;
    let product = Driver::new(compiler)
        .check(request, &mut Meter::new(false))
        .unwrap();
    assert!(
        product.accepted(),
        "{:?} {:?}",
        product.diagnostics,
        product.incomplete
    );
    let options = NativeOptions::development(
        compiler,
        crate::host::HOST_TARGET.triple().into(),
        PathBuf::new(),
        crate::native::Link::Driver(PathBuf::new()),
        PathBuf::new(),
        dir.join("cas"),
    );
    let store = CodeStore::new(dir.join("code"));
    let reached = product.reachable_recipe(&entry, &options).unwrap();
    let (root, _) = product
        .publish_recipe(&entry, &reached, &options, &store, 16 << 20)
        .unwrap();
    drop(reached);
    drop(product);
    admit_local(
        compiler,
        &store,
        root,
        &local_admission_limits(),
        &NativeSemantics,
    )
    .unwrap()
}

#[test]
fn fixed_wire_keeps_the_serving_root_without_a_development_supplier() {
    let dir = tempfile::tempdir().unwrap();
    let release = scoped_release(dir.path(), true);
    assert!(matches!(
        release.recipe().serve().unwrap().role,
        wire::Role::Serve(wire::Serve::Place(_))
    ));
    assert!(release.checked_startup(None).unwrap().is_none());
}

#[test]
fn startup_projection_checks_the_scoped_installed_provider() {
    use dev_config::{DevProvider, StartupPlan};
    let dir = tempfile::tempdir().unwrap();
    let mut release = scoped_release(dir.path(), false);
    let mut export = release.serving(true, None, |_| ());
    let source = release.source();
    crate::meter::trace::begin();
    let startup = dev_config::project(release.recipe(), &export, &source)
        .unwrap()
        .unwrap();
    let lookups = crate::meter::trace::work("startup target package lookups");
    assert!(lookups > 0 && lookups < export.addresses.len() as u64);
    class_install::roles(&export, &release.recipe().toolchain, &source, None).unwrap();
    assert_eq!(crate::meter::trace::work("class role package lookups"), 2);
    assert!(matches!(
        class_install::roles(&export, &[], &source, None),
        Err(NativeStop::Entry(reason)) if reason == "Place requires one checked Runner `class_install_projection`"
    ));
    assert!(matches!(
        startup.plan.dev_provider(),
        Some(DevProvider::Wire)
    ));
    assert!(startup.supply.input_kinds().is_empty());
    check_frozen_wire_binding(
        &CodeStore::new(dir.path().join("code")),
        &release,
        &mut export,
        &startup,
    );
    assert!(
        export
            .units
            .keys()
            .any(|id| id.definition.0.name == "checked_dev_wire_bootstrap")
    );
    assert!(
        !export
            .units
            .keys()
            .any(|id| id.definition.0.name == "capture_dev_mint")
    );
    for (args, expected) in [(vec!["inspect-held".to_string()], 0), (vec![], 1)] {
        let (arm, selected) = startup.plan.select(&args).unwrap();
        assert_eq!(arm, expected);
        assert!(selected.is_unit_wire());
        assert_eq!(selected.triggers.is_some(), arm == 1);
        assert_eq!(selected.attempt.is_some(), arm == 1);
        assert!(
            startup
                .supply
                .initialize(5, arm, selected.n_place, 1000, &[])
                .is_some()
        );
        assert!(
            startup
                .supply
                .initialize(5, arm, selected.n_place, 1000, &[1])
                .is_none()
        );
    }
    let StartupPlan::HasArg { flag, yes, no } = &startup.plan else {
        panic!("expected two scoped startup arms")
    };
    let refuses = |yes, no| {
        let changed = StartupPlan::HasArg {
            flag: flag.clone(),
            yes,
            no,
        };
        assert!(changed.dev_provider().is_none());
    };
    let mut wrong = yes.clone();
    wrong.wire.as_mut().unwrap().limits[0].1 = 0;
    refuses(wrong, no.clone());
    let mut wrong = no.clone();
    wrong.attempt = None;
    refuses(yes.clone(), wrong);
    let mut wrong = no.clone();
    wrong.triggers = None;
    refuses(yes.clone(), wrong);
    let mut wrong = no.clone();
    wrong.triggers.as_mut().unwrap().entries[0].granted = false;
    refuses(yes.clone(), wrong);
    let mut wrong = no.clone();
    wrong.bind.as_mut().unwrap().slots.push(0);
    refuses(yes.clone(), wrong);

    let wrapper = export
        .units
        .keys()
        .find(|id| id.definition.0.name == "dev_provider")
        .unwrap()
        .clone();
    let full = export.units.len();
    let targets: std::collections::BTreeSet<_> = export
        .addresses
        .iter()
        .filter(|(id, _)| {
            id.definition.0.modules == ["runner"]
                && matches!(
                    id.definition.0.name.as_str(),
                    "checked_dev_wire_bootstrap"
                        | "serve_checked"
                        | "serve_installed"
                        | "serve_installed_reattaching_front"
                        | "store_hosted"
                )
        })
        .map(|(_, &address)| address)
        .collect();
    let required: Vec<_> = export
        .units
        .iter()
        .filter(|(id, unit)| {
            unit.has_pack_exports
                || targets.contains(&export.addresses[*id])
                || unit
                    .dependencies
                    .iter()
                    .any(|address| targets.contains(address))
        })
        .map(|(_, unit)| unit.code.body.hash)
        .collect();
    let specialized = export.units.remove(&wrapper).unwrap();
    assert!(matches!(
        dev_config::project(release.recipe(), &export, &source),
        Err(NativeStop::Entry(why)) if why == "unproved development provider specialization"
    ));
    export.units.insert(wrapper, specialized);
    let factory = Identity::plain(DefPath::from_full("runner@1/runner/dev_fixture_serve").unwrap());
    let factory_unit = export.units.remove(&factory).unwrap();
    assert!(!factory_unit.has_pack_exports);
    let code = factory_unit.code;
    let factory_object = code
        .pack
        .map_or(code.body, |i| release.recipe().packs[i as usize]);
    assert!(matches!(
        dev_config::project(release.recipe(), &export, &source),
        Err(NativeStop::Entry(why)) if why == "missing checked startup provider"
    ));
    drop(export);
    let root = release.root();
    drop(release);
    let store = CodeStore::new(dir.path().join("code"));
    let mut frames = crate::code_admission::DevFrames::default();
    for _ in 0..2 {
        let admitted = frames
            .admit_serving(
                hirsel_compiler_id::IDENTITY,
                &store,
                root,
                &local_admission_limits(),
            )
            .unwrap();
        let checked = admitted
            .checked_startup(Some(&mut frames))
            .unwrap()
            .unwrap();
        assert_eq!(checked.binding, startup.binding);
        assert_eq!(checked.plan, startup.plan);
        assert_eq!(checked.supply.input_kinds(), startup.supply.input_kinds());
        let order = &*frames.startup_projection().0;
        assert!(order.len() < full);
        assert!(required.iter().all(|body| order.contains(body)));
    }
    let admitted = frames
        .admit_serving(
            hirsel_compiler_id::IDENTITY,
            &store,
            root,
            &local_admission_limits(),
        )
        .unwrap();
    std::fs::remove_file(store.path(ObjectKind::Body, factory_object.hash)).unwrap();
    assert!(matches!(
        admitted.checked_startup(Some(&mut frames)),
        Err(NativeStop::Archive(AdmissionError::Missing(hash))) if hash == factory_object.hash
    ));
}

// The unit Wire subset of runner-startup-plan.hirsel, in codec field order.
fn frozen_wire_bytes(plan: &dev_config::StartupPlan) -> Vec<u8> {
    fn bytes(out: &mut Vec<u8>, value: &[u8]) {
        out.extend((value.len() as u32).to_le_bytes());
        out.extend(value);
    }
    fn mint(out: &mut Vec<u8>, value: &dev_config::MintFact) {
        bytes(out, &value.identity);
        out.extend(value.mint_bytes.to_le_bytes());
        out.extend(value.mint_steps.to_le_bytes());
        out.extend(0u32.to_le_bytes()); // slots
    }

    let dev_config::StartupPlan::HasArg { flag, yes, no } = plan else {
        panic!("expected HasArg")
    };
    let mut out = 3u32.to_le_bytes().to_vec();
    bytes(&mut out, flag.as_bytes());
    for arm in [yes, no] {
        out.extend(arm.n_place.to_le_bytes());
        out.extend(arm.max_sessions.to_le_bytes());
        out.extend(u32::from(arm.publisher_bytes.is_some()).to_le_bytes());
        if let Some(value) = arm.publisher_bytes {
            out.extend(value.to_le_bytes());
        }
        out.extend(0u32.to_le_bytes()); // needs
        let wire = arm.wire.as_ref().unwrap();
        out.extend(1u32.to_le_bytes());
        bytes(&mut out, b"DeadlineOnly");
        out.extend(1u32.to_le_bytes());
        bytes(&mut out, &wire.identities[0]);
        out.extend([0; 8]); // routes, entries
        out.extend(2u32.to_le_bytes());
        for (key, value) in &wire.limits {
            bytes(&mut out, key.as_bytes());
            out.extend(value.to_le_bytes());
        }
        out.extend([0; 8]); // slots, HTTP
        out.extend(u32::from(arm.triggers.is_some()).to_le_bytes());
        if let Some(group) = &arm.triggers {
            bytes(&mut out, b"Triggers");
            out.extend([0; 8]); // identities, routes
            out.extend((group.entries.len() as u32).to_le_bytes());
            for entry in &group.entries {
                bytes(&mut out, &entry.path);
                bytes(&mut out, &entry.schema);
                out.push(1); // granted
                out.extend(0u32.to_le_bytes()); // host
            }
            out.extend([0; 8]); // limits, slots
        }
        out.extend(u32::from(arm.attempt.is_some()).to_le_bytes());
        if let Some(attempt) = &arm.attempt {
            mint(&mut out, attempt);
        }
        out.extend(1u32.to_le_bytes());
        mint(&mut out, arm.bind.as_ref().unwrap());
        out.extend([0; 16]); // claim, members, hub, call
    }
    out
}

fn expected_wire_digest(ty: ContentHash, bytes: &[u8]) -> ContentHash {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    for part in [b"hirsel.dev-config.v1".as_slice(), &ty.0, bytes] {
        hash.update((part.len() as u64).to_le_bytes());
        hash.update(part);
    }
    ContentHash(hash.finalize().into())
}

fn wire_edits(original: &dev_config::StartupPlan) -> Vec<(String, dev_config::StartupPlan)> {
    use dev_config::StartupPlan;
    fn rename(identity: &mut [u8]) {
        let name = b"dev_fixture_";
        let at = identity
            .windows(name.len())
            .position(|w| w == name)
            .unwrap();
        identity[at] = b'e';
    }

    let mut selector = original.clone();
    let StartupPlan::HasArg { flag, .. } = &mut selector else {
        unreachable!()
    };
    flag.push_str("-other");
    let mut cases = vec![("selector".to_owned(), selector)];
    for triggers in [false, true] {
        let arm = if triggers { "no" } else { "yes" };
        let mut case = |field: &str, edit: fn(&mut dev_config::ClosedPlan)| {
            let mut plan = original.clone();
            let StartupPlan::HasArg { yes, no, .. } = &mut plan else {
                unreachable!()
            };
            edit(if triggers { no } else { yes });
            cases.push((format!("{arm} {field}"), plan));
        };
        case("place budget", |p| p.n_place += 1);
        case("sessions", |p| p.max_sessions += 1);
        case("publisher bytes", |p| {
            *p.publisher_bytes.as_mut().unwrap() += 1
        });
        case("publisher absent", |p| p.publisher_bytes = None);
        case("verifier", |p| {
            rename(&mut p.wire.as_mut().unwrap().identities[0])
        });
        case("bind_bytes", |p| p.wire.as_mut().unwrap().limits[0].1 += 1);
        case("bind_steps", |p| p.wire.as_mut().unwrap().limits[1].1 += 1);
        case("Bind identity", |p| {
            rename(&mut p.bind.as_mut().unwrap().identity)
        });
        case("Bind bytes", |p| p.bind.as_mut().unwrap().mint_bytes += 1);
        case("Bind steps", |p| p.bind.as_mut().unwrap().mint_steps += 1);
        if triggers {
            case("Attempt identity", |p| {
                rename(&mut p.attempt.as_mut().unwrap().identity)
            });
            case("Attempt bytes", |p| {
                p.attempt.as_mut().unwrap().mint_bytes += 1
            });
            case("Attempt steps", |p| {
                p.attempt.as_mut().unwrap().mint_steps += 1
            });
            case("granted trigger path", |p| {
                rename(&mut p.triggers.as_mut().unwrap().entries[0].path)
            });
            case("additional granted trigger", |p| {
                let entries = &mut p.triggers.as_mut().unwrap().entries;
                let mut other = entries[0].clone();
                rename(&mut other.path);
                entries.push(other);
            });
            case("triggers and attempt absent", |p| {
                p.triggers = None;
                p.attempt = None;
            });
            case("granted trigger schema", |p| {
                let row = &mut p.triggers.as_mut().unwrap().entries[0];
                assert!(row.granted);
                assert_eq!(row.schema, [3, 0, 0, 0, 0, 6]); // u64
                row.schema[5] = 7; // i8
            });
        }
    }
    cases
}

fn check_frozen_wire_binding(
    store: &CodeStore,
    release: &VerifiedRelease,
    export: &mut ExportClosure<()>,
    startup: &dev_config::Startup,
) {
    use dev_config::{DevConfigRefusal, DevProvider, Startup, verify_config_digest};
    let source = release.source();
    let id = Identity::plain(DefPath::from_full("runner@1/runner/dev_fixture_startup").unwrap());
    let original = export.units[&id].code;
    let literal = source.read_module(&original).unwrap();
    let ty = literal.signatures[literal.functions[0].signature.index()]
        .dest
        .unwrap();
    let hash = literal.closure(ty).hash;
    let bytes = literal.statics[0].literal_bytes().unwrap();
    let pinned = startup.binding;
    let frozen = frozen_wire_bytes(&startup.plan);
    assert_eq!(frozen, bytes);
    assert_eq!(pinned.config, expected_wire_digest(hash, &frozen));
    verify_config_digest(hash, pinned.config, bytes).unwrap();
    let listed = ObjectRef {
        hash: release.root(),
        len: release.recipe_bytes().len() as u64,
    };
    let budget = hirsel_code_admission::limits::control_limits().decoded_bytes as u64;
    let compiler = hirsel_compiler_id::IDENTITY;
    let (_, annex) = read_serve_entry(store, release.recipe(), budget).unwrap();
    let launch = retained_launch_plan(release.recipe(), &annex, compiler).unwrap();
    let proof = || PackedLaunchProof::read(store, listed, budget, compiler).unwrap();
    let installed = proof();
    let (serving, admitted) = installed.launch().unwrap();
    assert_eq!(serving.root, listed.hash);
    assert_eq!(admitted, launch);
    let supplied = installed.into_startup(&admitted, pinned).unwrap();
    assert_eq!(supplied.binding, pinned);
    assert_eq!(supplied.plan, startup.plan);
    let mut stale = admitted.clone();
    stale.root_limit ^= 1;
    assert_eq!(
        proof().into_startup(&stale, pinned).err().as_deref(),
        Some("development launch plan changed"),
    );
    let mut wrong = pinned;
    wrong.constructor.0[0] ^= 1;
    assert!(proof().into_startup(&admitted, wrong).is_err());
    assert!(PackedLaunchProof::read(store, listed, 1, compiler).is_err());
    let read = |binding| Startup::read_packed(store, listed, budget, compiler, &launch, binding);
    assert_eq!(read(pinned).unwrap().plan, startup.plan);
    let mismatch = DevConfigRefusal::InvalidEvaluation(
        "startup configuration bytes do not match pinned digest".into(),
    );

    for (field, expected) in wire_edits(&startup.plan) {
        let changed = frozen_wire_bytes(&expected);
        let config = expected_wire_digest(hash, &changed);
        assert!(
            matches!(expected.dev_provider(), Some(DevProvider::Wire)),
            "{field}"
        );
        let mut module = literal.clone();
        dev_config::frozen::install(&mut module, FuncId(0), changed.clone());
        let body = normal::encode(&module, FuncId(0));
        let code = &mut export.units.get_mut(&id).unwrap().code;
        code.body = store.put(ObjectKind::Body, &body.bytes).unwrap();
        code.pack = None;
        let projected = dev_config::project(release.recipe(), export, &source)
            .unwrap()
            .unwrap();
        assert_eq!(projected.plan, expected, "{field}");
        assert_ne!(config, pinned.config, "{field}");
        assert_eq!(
            projected.binding,
            hirsel_mod::DevBinding { config, ..pinned },
            "{field}"
        );
        verify_config_digest(hash, config, &changed).unwrap();
        assert_eq!(
            verify_config_digest(hash, pinned.config, &changed),
            Err(mismatch.clone()),
            "{field}"
        );
        assert_eq!(
            read(projected.binding).err(),
            Some(format!("entry: {mismatch}")),
            "{field}"
        );
    }
    export.units.get_mut(&id).unwrap().code = original;
    let restored = dev_config::project(release.recipe(), export, &source)
        .unwrap()
        .unwrap();
    assert_eq!(restored.plan, startup.plan);
    assert_eq!(restored.binding, pinned);
}

#[test]
fn packed_install_resolves_views_in_one_pass_over_body_packs() {
    // More packs than the decoded cache holds, with identity order crossing
    // every pack boundary twice.
    let dir = tempfile::tempdir().unwrap();
    let store = CodeStore::new(dir.path());
    let mut packs = Vec::new();
    let mut units = BTreeMap::new();
    let positions = hirsel_core_ir::source::SourceMap::default();
    let mut callers = Vec::new();
    for (pack, names) in ["af", "bg", "ch", "di", "ej"].into_iter().enumerate() {
        let mut builder = PackedClosureBuilder::default();
        for name in names.chars() {
            let mut module = hirsel_core_ir::text::parse(&format!(
                r#"core v1
type t0 = own "app@1/main/Row" {{ first: u64, rest: array 31 u64 }}
sig g0 = (&view t0) -> () dest view t0 in (0)
inst n0 = app@1/main/{name} [] []
fn f0 = n0 g0 {{
  addr a0 = v0 : t0
  addr a1 = v1 : t0
b0(v0: ptr(place t0), v1: ptr(place t0)):
  address a0
  address a1
  copy a0, a1, whole
  return
}}
"#
            ))
            .unwrap();
            let id = Identity::plain(module.instances[0].definition.clone());
            let mut unit = prepare_unit(&module, FuncId(0), &positions.positions());
            unit.code.pack = Some(pack as u32);
            builder
                .add_body(
                    unit.code.body.hash,
                    &normal::encode(&module, FuncId(0)).bytes,
                    &unit.annex.encode(),
                )
                .unwrap();
            module.functions[0].body = None;
            callers.push((module, hirsel_core_ir::symbol(id.digest())));
            units.insert(id, unit);
        }
        let packed = compress_pack(&builder.encode()).unwrap();
        packs.push(store.put(ObjectKind::Body, &packed).unwrap());
    }
    let source = Arc::new(BodySource::store(store, None, &packs));
    for unit in units.values_mut() {
        unit.module = UnitModule::Admitted(Arc::new(AdmittedModule::new(
            Arc::clone(&source),
            unit.code,
            Vec::new(),
        )));
    }
    let contracts = unit::view_contracts(&units, Vec::new()).unwrap();
    assert_eq!(source.pack_loads(), [0, 1, 2, 3, 4]);
    for (caller, symbol) in callers {
        assert!(!contracts.imports(&caller, &[symbol]).is_empty());
    }
}

#[test]
fn runtime_place_projection_reads_each_selected_pack_once() {
    let dir = tempfile::tempdir().unwrap();
    let store = CodeStore::new(dir.path());
    let mut fixture = Fixture::new("e");
    fixture.recipe.launch.exit_status = true;
    let mut packs = Vec::new();
    let mut units = BTreeMap::new();
    let mut addresses = BTreeMap::new();
    let mut bodies = Vec::new();
    for (pack, names) in ["bd", "ac", "e"].into_iter().enumerate() {
        let mut builder = PackedClosureBuilder::default();
        for name in names.chars() {
            let module = if name == 'e' {
                hirsel_core_ir::text::parse(DESCRIBE_ENTRY).unwrap()
            } else {
                hirsel_core_ir::text::parse(&format!(
                    "core v1\nsig g0 = () -> ()\ninst n0 = app@1/main/{name} [] []\n\
                 fn f0 = n0 g0 {{\nb0:\n  return\n}}\n"
                ))
                .unwrap()
            };
            let positions = hirsel_core_ir::source::SourceMap::default();
            let (encoded, mut annex) =
                normal::encode_with_annex(&module, FuncId(0), &positions.positions());
            if name == 'e' {
                annex.1 = Some(Vec::new());
                fixture.recipe.exports[0].signature = normal::signature(&module, FuncId(0));
            }
            let annex_bytes = annex.encode();
            let body = ObjectRef {
                hash: ObjectKind::Body.hash(&encoded.bytes),
                len: encoded.bytes.len() as u64,
            };
            let code = BodyRef {
                body,
                annex: ObjectRef {
                    hash: ObjectKind::Annex.hash(&annex_bytes),
                    len: annex_bytes.len() as u64,
                },
                pack: Some(pack as u32),
            };
            builder
                .add_body(body.hash, &encoded.bytes, &annex_bytes)
                .unwrap();
            let id = Identity::plain(module.instances[0].definition.clone());
            let slots = encoded
                .slots
                .iter()
                .map(|slot| Binding::External(addresses[&slot.identity(&module)]))
                .collect();
            let address = fixture.group(&[(code, slots)], 0);
            addresses.insert(id.clone(), address);
            fixture.recipe.bodies.push(code);
            if name == 'e' {
                fixture.recipe.exports[0].address = address;
            }
            units.insert(
                id,
                AssemblyUnit {
                    code,
                    module: (),
                    values: Vec::new(),
                    annex: crate::code_admission::AdmittedAnnex::decoded(Arc::new(annex)),
                    builtins: Vec::new(),
                    dependencies: Arc::from([]),
                    builtin_identities: Arc::from([]),
                    has_pack_exports: false,
                },
            );
            if name != 'e' {
                bodies.push(body.hash);
            }
        }
        let packed = compress_pack(&builder.encode()).unwrap();
        packs.push(store.put(ObjectKind::Body, &packed).unwrap());
    }
    bodies.sort_unstable();
    let serving = ExportClosure {
        units,
        addresses: Arc::new(addresses),
    };
    let source = Arc::new(BodySource::store(store.clone(), None, &packs));
    let mut decoded_order = Vec::new();
    let projected = project_place(&serving, &bodies, &source, |identity, module| {
        let module = module.into_module();
        assert_eq!(module.instances[0].definition, identity.definition);
        decoded_order.push(identity.definition.0.name.clone());
        Ok(AdmittedModule::owned(module))
    })
    .unwrap();
    assert_eq!(source.pack_loads(), [0, 1]);
    assert_eq!(decoded_order, ["b", "d", "a", "c"]);
    let mut canonical_order = Vec::new();
    for (identity, unit) in projected.units {
        assert_eq!(
            unit.module.module().instances[0].definition,
            identity.definition
        );
        assert_eq!(projected.addresses[&identity], serving.addresses[&identity]);
        canonical_order.push(identity.definition.0.name.clone());
    }
    assert_eq!(canonical_order, ["a", "b", "c", "d"]);
    assert_eq!(projected.addresses.len(), canonical_order.len());

    fixture.recipe.packs = packs.clone();
    fixture.recipe.packs.sort_by_key(|pack| pack.hash);
    for code in &mut fixture.recipe.bodies {
        let hash = packs[code.pack.unwrap() as usize].hash;
        code.pack = Some(
            fixture
                .recipe
                .packs
                .binary_search_by_key(&hash, |p| p.hash)
                .unwrap() as u32,
        );
    }
    fixture.recipe.bodies.sort_by_key(|code| code.body.hash);
    for group in &fixture.recipe.groups {
        fixture.publish_object(&store, ObjectKind::Group, *group);
    }
    let root = store
        .put(ObjectKind::Recipe, &fixture.recipe.encode())
        .unwrap();
    let mut warm = crate::code_admission::admit_local(
        hirsel_compiler_id::IDENTITY,
        &store,
        root.hash,
        &limits(),
        &NativeSemantics,
    )
    .unwrap();
    let loads = warm.source().pack_loads();
    let mut order = vec![bodies[2], ContentHash::default(), bodies[0], bodies[2]];
    let mut rows = crate::code_admission::ProjectionRows::default();
    crate::meter::trace::begin();
    let mut export = warm.serving(true, Some((&mut order, &mut rows)), |module| module);
    assert_eq!(crate::meter::trace::work("projection ordered members"), 2);
    assert_eq!(
        order,
        serving
            .units
            .values()
            .map(|u| u.code.body.hash)
            .collect::<Vec<_>>()
    );
    assert_eq!(export.addresses, serving.addresses);
    let include = bodies.iter().copied().collect();
    class_install::select(
        &mut export,
        &include,
        ExportClosure {
            units: BTreeMap::new(),
            addresses: Arc::default(),
        },
    );
    assert_eq!(export.addresses, projected.addresses);
    assert_eq!(
        export
            .units
            .keys()
            .map(|id| id.definition.0.name.clone())
            .collect::<Vec<_>>(),
        canonical_order
    );
    assert_eq!(warm.source().pack_loads(), loads);

    let verified = crate::code_admission::admit_local_serving(
        hirsel_compiler_id::IDENTITY,
        &store,
        root.hash,
        &limits(),
        &NativeSemantics,
    )
    .unwrap();
    let root = verified.root();
    let digest = ContentHash::of_bytes(b"executable");
    let mut view = verified
        .describe_view(crate::native::recipe_build::DescribeProduct::Executable(
            digest,
        ))
        .unwrap();
    let header = view.header().to_vec();
    let result = crate::native::recipe_build::evaluate_packed_describe(
        &header, root, digest, None, &mut view,
    )
    .unwrap();
    assert_eq!(result.status, 37, "{:?}", result.stderr);
    assert_eq!(
        view.reads(),
        crate::native::recipe_build::DescribeReads {
            members: 5,
            packs: 3
        }
    );
}

const DESCRIBE_ENTRY: &str = r#"core v1
type t0 = own "core@1/core/Exit" { status: u8 }
type t1 = own "Result" | Ok { } | Error { error: t0 }
sig g0 = () -> () dest t1
sig g1 = () -> ()
inst n0 = app@1/main/e [] []
inst n1 = app@1/main/a [] []
inst n2 = app@1/main/b [] []
inst n3 = app@1/main/c [] []
inst n4 = app@1/main/d [] []
fn f0 = n0 g0 {
  addr a0 = v0 : t1
  addr a1 = a0 case 1 0 : t0
  addr a2 = a1 field 0 : u8
b0(v0: ptr(place t1)):
  step
  call f1 g1 ()
  step
  call f2 g1 ()
  step
  call f3 g1 ()
  step
  call f4 g1 ()
  v1: u8 = const 37
  address a0
  set_case a0, 1
  address a1
  address a2
  store a2, v1
  return
}
fn f1 = n1 g1 extern
fn f2 = n2 g1 extern
fn f3 = n3 g1 extern
fn f4 = n4 g1 extern
"#;

type Projected = (
    Vec<(Identity, BodyRef, Vec<ContentHash>, Vec<u32>, Vec<Identity>)>,
    BTreeMap<Identity, ContentHash>,
);

fn projected(export: ExportClosure<()>) -> Projected {
    let units = export
        .units
        .into_iter()
        .map(|(identity, unit)| {
            (
                identity,
                unit.code,
                unit.dependencies.to_vec(),
                unit.builtins,
                unit.builtin_identities.to_vec(),
            )
        })
        .collect();
    (units, Arc::unwrap_or_clone(export.addresses))
}

#[test]
fn retained_projection_rows_project_each_edit_as_a_cold_projection_does() {
    use crate::test_fixtures::admission::identity;
    let dir = tempfile::tempdir().unwrap();
    let store = CodeStore::new(dir.path());
    let widen = Identity::plain(DefPath::core("float.widen"));
    let version = hirsel_core_ir::address::builtin_semantics_number(&widen.definition).unwrap();
    let uses = |names: &[&str]| {
        names
            .iter()
            .enumerate()
            .map(|(i, name)| {
                format!(
                    "inst n{n} = app@1/main/{name} [] []\nfn f{n} = n{n} g0 extern\n",
                    n = i + 1
                )
            })
            .collect::<String>()
    };
    let calls = |count: usize| {
        (1..=count)
            .map(|n| format!("call f{n} g0 ()\n"))
            .collect::<String>()
            + "return"
    };
    let publish = |fixture: &Fixture| {
        for (key, bytes) in &fixture.objects {
            store.put(key.kind, bytes).unwrap();
        }
        store
            .put(ObjectKind::Recipe, &fixture.recipe.encode())
            .unwrap()
            .hash
    };
    let recipe = |leaf: &str, with_builtin: bool, misbound: bool| {
        let mut fixture = Fixture::new("e");
        let a = fixture.body("a", "()", "", leaf);
        let a = fixture.group(&[(a, vec![])], 0);
        let b = fixture.body("b", "()", &uses(&["c"]), &calls(1));
        let c = fixture.body("c", "()", &uses(&["b"]), &calls(1));
        let cycle = [
            (b, vec![Binding::Internal(1)]),
            (c, vec![Binding::Internal(0)]),
        ];
        let b = fixture.group(&cycle, 0);
        let d = fixture.body("d", "()", &uses(&["a"]), &calls(1));
        let d = fixture.group(&[(d, vec![Binding::External(a)])], 0);
        let mut callees = vec!["b", "d"];
        let mut slots = vec![
            Binding::External(b),
            Binding::External(if misbound { a } else { d }),
        ];
        if with_builtin {
            let w = fixture.body("w", "()", "", "builtin_use core@1/float/widen\nreturn");
            let w = fixture.group(&[(w, vec![Binding::Builtin(version)])], 0);
            callees.push("w");
            slots.push(Binding::External(w));
        }
        let e = fixture.body("e", "()", &uses(&callees), &calls(callees.len()));
        fixture.recipe.exports[0].address = fixture.group(&[(e, slots)], 0);
        publish(&fixture)
    };
    let admit = |root| {
        crate::code_admission::admit_local(
            hirsel_compiler_id::IDENTITY,
            &store,
            root,
            &limits(),
            &NativeSemantics,
        )
    };
    let cold = |root| projected(admit(root).unwrap().serving(true, None, |_| ()));

    let compiler = hirsel_compiler_id::IDENTITY;
    let mut frames = crate::code_admission::DevFrames::default();
    let mut cycle = None;
    let mut warm = |root| {
        let mut verified = frames
            .admit_serving(compiler, &store, root, &limits())
            .unwrap();
        let export = verified.serving(true, Some(frames.startup_projection()), |_| ());
        let dependencies = &export.units[&identity("b")].dependencies;
        if let Some(previous) = cycle.replace(Arc::clone(dependencies)) {
            assert!(Arc::ptr_eq(&previous, dependencies));
        }
        projected(export)
    };
    let base = recipe("return", true, false);
    let edited = recipe("v0: u64 = const 1\nreturn", true, false);
    let dropped = recipe("v0: u64 = const 1\nreturn", false, false);
    let refused = recipe("return", false, true);

    let first = warm(base);
    assert_eq!(first, cold(base));
    assert!(first.0.iter().any(|unit| unit.4 == [widen.clone()]));
    let d = first.0.iter().find(|unit| unit.0 == identity("d")).unwrap();
    let a = first.1[&identity("a")];
    assert_eq!(d.2, [a]);

    let after_edit = warm(edited);
    assert_eq!(after_edit, cold(edited));
    let moved = after_edit
        .0
        .iter()
        .find(|unit| unit.0 == identity("d"))
        .unwrap();
    assert_eq!(moved.1.body, d.1.body);
    assert_ne!(moved.2, d.2);

    assert_eq!(warm(dropped), cold(dropped));
    let refusal = admit(refused).err().map(|e| e.to_string());
    assert!(refusal.is_some());
    assert_eq!(warm(base), cold(base));
    assert_eq!(warm(edited), cold(edited));
    let expected_order: Vec<_> = after_edit.0.iter().map(|unit| unit.1.body.hash).collect();
    assert_eq!(*frames.startup_projection().0, expected_order);
    let bad = frames
        .admit_serving(compiler, &store, refused, &limits())
        .err()
        .unwrap();
    assert_eq!(Some(bad.to_string()), refusal);
    let mut small = limits();
    small.recipe_bytes = 1;
    let reject = frames
        .admit_serving(compiler, &store, edited, &small)
        .err()
        .unwrap();
    assert_eq!(
        reject.limit_kind(),
        Some(crate::code_admission::Limit::RecipeBytes)
    );
    assert_eq!(*frames.startup_projection().0, expected_order);
    let other = hirsel_core_ids::CompilerIdentity::new(ContentHash::of_bytes(b"other compiler"));
    let mut verified = frames
        .admit_serving(other, &store, edited, &limits())
        .unwrap();
    assert!(frames.startup_projection().0.is_empty());
    let export = verified.serving(true, Some(frames.startup_projection()), |_| ());
    assert!(!Arc::ptr_eq(
        &cycle.unwrap(),
        &export.units[&identity("b")].dependencies
    ));
    assert_eq!(projected(export), after_edit);
}
