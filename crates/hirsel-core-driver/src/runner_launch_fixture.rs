use super::*;
use crate::prelude::*;
use std::collections::BTreeMap;

pub(crate) fn runner_launch_fixture(
    directory: &Path,
    runner_override: Option<&Path>,
) -> Arc<CheckProduct> {
    let request = runner_request(directory, runner_override);
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(request, &mut Meter::new(false))
        .unwrap();
    assert!(
        product.accepted(),
        "{:?} {:?}",
        product.diagnostics,
        product.incomplete
    );
    product
}

fn runner_request(directory: &Path, runner_override: Option<&Path>) -> CheckRequest {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut request = CheckRequest::program(
        &root.join("core/programs/runner"),
        &root.join("core"),
        &directory.join("store"),
    )
    .unwrap();
    request.entry = None;
    let runner = request
        .inputs
        .packages
        .iter_mut()
        .find(|package| package.package == crate::package("runner"))
        .unwrap();
    if let Some(path) = runner_override {
        let source = runner
            .sources
            .iter_mut()
            .find(|source| source.file.ends_with("runner.hirsel"))
            .unwrap();
        source.file = path.to_owned();
        source.captured = None;
    }
    let file = root.join("crates/hirsel-core-driver/src/testdata/runner_launch.hirsel");
    runner.sources.push(hirsel_core_resolve::ModuleSource {
        package_path: None,
        foreign: None,
        captured: Some(hirsel_core_resolve::CapturedSource {
            bytes: std::fs::read(&file).unwrap().into(),
            name: None,
            on_disk: true,
            test: true,
        }),
        file,
        modules: vec!["runner_launch".into()],
        signatures: false,
    });
    request
}

pub(crate) fn run_runner_launch(
    product: &CheckProduct,
    name: &str,
    n_place: u64,
    describe: bool,
) -> eval::Report {
    let identity = hirsel_core_ir::Identity::plain(
        DefPath::from_full(&format!("runner@1/runner_launch/{name}")).unwrap(),
    );
    let units = product
        .units([identity.clone()], crate::InstanceLimit::fixed(65_536))
        .unwrap();
    let modules = units.modules().unwrap();
    let (module, entry) = hirsel_core_materialize::join(&modules, &identity).unwrap();
    let launch = hirsel_core_ids::launch::Metadata::embedded(
        Some([7; 32]),
        "test-target",
        n_place,
        describe,
    );
    eval::run_launch(&module, entry, &[0, 1, 2], 64 * 1024 * 1024, &[], &launch)
}

#[test]
fn cached_activation_keeps_table_and_capture_layouts() {
    use hirsel_mod::{BindingOperation, Module};
    let directory = tempfile::tempdir().unwrap();
    let compiler = hirsel_compiler_id::IDENTITY;
    let exports = [crate::ExportSelection::plain(
        DefPath::from_full("runner@1/runner_launch/place").unwrap(),
    )];
    let product = Driver::new(compiler)
        .check_pack_exports(
            runner_request(directory.path(), None),
            &exports,
            &mut Meter::new(false),
        )
        .unwrap();
    assert!(product.accepted(), "{:?}", product.diagnostics);
    let options = crate::native::NativeOptions::module(
        compiler,
        hirsel_core_layout::Target::X86_64Linux.triple().into(),
        directory.path().join("cas"),
    );
    let build = |meter: &mut Meter| {
        product
            .build_pack_module(&exports, &options, meter)
            .unwrap()
    };
    let cold = build(&mut Meter::new(false));
    let mut meter = Meter::new(true);
    let warm = build(&mut meter);
    let module = Module::parse(&warm).unwrap();
    let table = module.binding_table().unwrap().unwrap();
    assert!(table.size > 0 && table.align.is_power_of_two());
    let rows: Vec<_> = module.binding_candidates().unwrap().unwrap().collect();
    for op in [BindingOperation::Compute, BindingOperation::TransactLocal] {
        let row = rows.iter().find(|row| row.operation == op).unwrap();
        assert!(row.align.is_power_of_two() && row.size.is_multiple_of(row.align));
    }
    assert!(meter.result.cache.local_hits.native_objects >= rows.len() as u64);
    assert_eq!(warm, cold);
}

#[test]
fn launch_digest_static_analysis_distinguishes_metadata_from_digest_on_lowered_runner() {
    let directory = tempfile::tempdir().unwrap();
    let runner = include_str!("../../../core/programs/runner/runner.hirsel");
    let source = format!(
        "{runner}\npub fn law_metadata_only() -> u64 {{\n launch_word(0u64, 0u64) + launch_word(5u64, 0u64)\n}}\npub fn law_digest_reader() -> u64 {{\n list.len(result.unwrap(launch_digest()))\n}}\n"
    );
    let path = directory.path().join("runner.hirsel");
    std::fs::write(&path, source).unwrap();
    let product = runner_launch_fixture(directory.path(), Some(&path));

    let metadata_id = hirsel_core_ir::Identity::plain(
        DefPath::from_full("runner@1/runner/law_metadata_only").unwrap(),
    );
    let metadata_units = product
        .units([metadata_id.clone()], crate::InstanceLimit::fixed(65_536))
        .unwrap();
    let metadata_modules = metadata_units.modules().unwrap();
    let (metadata_mod, metadata_entry) =
        hirsel_core_materialize::join(&metadata_modules, &metadata_id).unwrap();
    assert!(
        !hirsel_core_ir::step_contexts::uses_launch_digest(
            &metadata_mod,
            &[metadata_entry],
            &BTreeMap::new(),
        ),
        "lowered non-digest launch_word(0/5) must keep launch_digest_unused = true"
    );

    let digest_id = hirsel_core_ir::Identity::plain(
        DefPath::from_full("runner@1/runner/law_digest_reader").unwrap(),
    );
    let digest_units = product
        .units([digest_id.clone()], crate::InstanceLimit::fixed(65_536))
        .unwrap();
    let digest_modules = digest_units.modules().unwrap();
    let (digest_mod, digest_entry) =
        hirsel_core_materialize::join(&digest_modules, &digest_id).unwrap();
    assert!(
        hirsel_core_ir::step_contexts::uses_launch_digest(
            &digest_mod,
            &[digest_entry],
            &BTreeMap::new(),
        ),
        "lowered launch_digest() must keep launch_digest_unused = false"
    );
}

#[test]
fn runner_sizing_description_and_pure_check() {
    let directory = tempfile::tempdir().unwrap();
    let product = runner_launch_fixture(directory.path(), None);
    let described = run_runner_launch(&product, "law_sized", 1024 * 1024, true);
    assert_eq!(described.outcome, eval::Outcome::Returned(vec![0]));
    let declaration = hirsel_sdk::Describe::read(&described.stdout)
        .unwrap()
        .sizing
        .expect("registered sizing declaration");
    let mut wire = hirsel_sdk::Reader::new(&declaration);
    assert_eq!(wire.count().unwrap(), 1, "declaration layout");
    assert_eq!(wire.count().unwrap(), 1, "RealtimeRoom profile");
    assert_eq!(wire.count().unwrap(), 1, "one owner row");
    assert_eq!(wire.name().unwrap(), "worker");
    assert_eq!(wire.count().unwrap(), 0, "root parent");
    assert_eq!(wire.word().unwrap(), 2, "two overlapping tasks");
    assert_eq!(wire.word().unwrap(), 262144);

    let entry = DefPath::from_full("runner@1/runner_launch/sized_check").unwrap();
    let triple = crate::host::HOST_TARGET.triple();
    let total = 2 * hirsel_core_layout::charge::task(0, 262144).unwrap();
    let root = total + 4096;
    let result = product.sizing_evidence(&entry, triple, Some(root)).unwrap();
    let mut proof = hirsel_sdk::Reader::new(&result);
    assert_eq!(proof.count().unwrap(), 0, "complete fit");
    assert_eq!(proof.word().unwrap(), root);
    assert_eq!(proof.count().unwrap(), 1, "RealtimeRoom profile");
    assert_eq!(proof.word().unwrap(), 4096, "largest admissible rung");
    assert_eq!(proof.word().unwrap(), total, "floor excludes root margin");
    assert_eq!(
        proof.word().unwrap(),
        total,
        "concurrent task records charged once"
    );
    assert_eq!(proof.word().unwrap(), 4096);
    assert_eq!(proof.word().unwrap(), 4096);
    let refusal = product
        .sizing_evidence(&entry, triple, Some(root - 1))
        .unwrap_err();
    assert!(refusal.contains("short by 1 B"), "{refusal}");
}

#[test]
fn confined_typed_cleanup() {
    use hirsel_core_check::validation::EvaluateRefused;

    let directory = tempfile::tempdir().unwrap();
    let triple = hirsel_core_layout::Target::X86_64Linux.triple();
    let entry = DefPath::from_full("runner@1/runner_launch/sized_check").unwrap();
    let product = runner_launch_fixture(directory.path(), None);
    let request = |root| product.sizing_request(&entry, triple, Some(root)).unwrap();
    let fit = request(528_960);
    let short = request(528_959);
    let section = |bytes: &Vec<u8>| {
        let header = u64::from_le_bytes(bytes[8..16].try_into().unwrap());
        24 + header as usize
    };
    assert_ne!(&fit[..section(&fit)], &short[..section(&short)]);
    assert_eq!(&fit[section(&fit)..], &short[section(&short)..]);
    drop(product);

    let runner = include_str!("../../../core/programs/runner/runner.hirsel");
    let source = format!(
        "{runner}\n{}",
        r#"
type Checkout { owner: Option[RoomLease] }
pub fn nested_drop(input: Bytes) -> Bytes {
    let v = Checkout(owner: None)
    drop(take v)
    clone(input)
}
"#
    );
    let path = directory.path().join("runner.hirsel");
    std::fs::write(&path, source).unwrap();
    let product = runner_launch_fixture(directory.path(), Some(&path));
    let entry = DefPath::from_full("runner@1/runner/nested_drop").unwrap();
    let Err(EvaluateRefused::Code(reason)) = product.sizing_request(&entry, triple, Some(528_960))
    else {
        panic!("nested cleanup was not refused at admission");
    };
    assert!(
        reason.contains("TrySend") && reason.contains("RoomLease"),
        "{reason}"
    );
}

#[test]
fn release_sizing_uses_the_selected_native_target_and_root() {
    use crate::code_admission::limits::control_limits;
    use hirsel_code_admission::code_store::CodeStore;
    use hirsel_code_admission::read_stored_recipe;
    use hirsel_core_layout::{Arch, Target};

    let work = tempfile::tempdir().unwrap();
    let app = work.path().join("app");
    std::fs::create_dir(&app).unwrap();
    std::fs::write(
        app.join("main.hirsel"),
        include_str!("testdata/target_sizing.hirsel"),
    )
    .unwrap();
    let core = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../core");
    let request = CheckRequest::program(&app, &core, &work.path().join("store")).unwrap();
    let entry = request.entry.clone().unwrap();
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(request, &mut Meter::new(false))
        .unwrap();
    assert!(product.accepted(), "{:?}", product.diagnostics);
    let sizing = DefPath::from_full("local/app@1/main/bounded").unwrap();
    let missing = DefPath::from_full("local/app@1/main/missing").unwrap();
    for triple in [
        "host",
        "wasm32-unknown-unknown",
        "aarch64-apple-ios-simulator",
    ] {
        assert_eq!(
            product.sizing_evidence(&missing, triple, None).unwrap_err(),
            "sizing requires a native target"
        );
    }

    let code = CodeStore::new(work.path().join("objects"));
    let options = crate::test_fixtures::native_options(
        hirsel_compiler_id::IDENTITY,
        crate::native::Backend::Cranelift,
        work.path(),
    );
    let publish = |target: Target, root| {
        let mut options = options.clone();
        options.target = target.triple().into();
        options.sizing = Some(sizing.clone());
        options.root_limit = root;
        let reached = product.reachable_recipe(&entry, &options).unwrap();
        let (hash, _) = product.publish_recipe(&entry, &reached, &options, &code, 0)?;
        let launch = read_stored_recipe(&code, hash, &control_limits())
            .unwrap()
            .launch;
        assert_eq!(launch.target, target.triple());
        assert_eq!(launch.root_limit, root);
        Ok::<_, NativeStop>(launch.sizing.unwrap())
    };
    let requires = |path: &str| {
        let mut proof = Vec::from([1, 0, 0, 0, 1, 0, 0, 0]);
        proof.extend_from_slice(&(path.len() as u32).to_le_bytes());
        proof.extend_from_slice(path.as_bytes());
        proof.extend_from_slice(b"\x04\0\0\0root");
        proof
    };
    for target in Target::ALL {
        let triple = target.triple();
        assert_eq!(
            product.sizing_evidence(&sizing, triple, None).unwrap(),
            requires(triple)
        );
        let (proof, reason) = match target.arch() {
            Arch::X86_64 => (9u32.to_le_bytes().to_vec(), "x86: short"),
            Arch::Aarch64 => (requires("arm"), "arm: short"),
        };
        assert_eq!(publish(target, 1_048_576).unwrap(), proof, "{triple}");
        let refusal = publish(target, 1_048_575).unwrap_err();
        assert!(
            matches!(&refusal, NativeStop::Entry(message) if message == reason),
            "{triple}: {refusal}"
        );
    }
    let target = Target::Aarch64Linux;
    assert_eq!(publish(target, 2 << 20).unwrap(), vec![7; 2 << 20]);
    let refusal = publish(target, (2 << 20) + 1).unwrap_err();
    assert!(
        matches!(&refusal, NativeStop::Entry(message) if message == "invalid program.sizing result"),
        "{refusal}"
    );
}

#[test]
fn runner_describe_capture_matches_reply_schema() {
    let directory = tempfile::tempdir().unwrap();
    let product = runner_launch_fixture(directory.path(), None);
    let report = run_runner_launch(&product, "law_main", 1024 * 1024, true);
    assert_eq!(report.outcome, eval::Outcome::Returned(vec![0]));
    assert_eq!(
        &report.stdout[4..8],
        &hirsel_core_ids::launch::DESCRIBE_VERSION.to_le_bytes()
    );
    for old in [3u32, 4, 5, 6, 7, 8, 9, 10, 11, 12, 14] {
        let mut raw = report.stdout.clone();
        raw[4..8].copy_from_slice(&old.to_le_bytes());
        assert_eq!(
            hirsel_sdk::Describe::read(&raw).err().unwrap().to_string(),
            format!("UnsupportedDescribeVersion({old}, 13)")
        );
    }
    let hooked = run_runner_launch(&product, "law_hooked", 1024 * 1024, true);
    assert_eq!(hooked.outcome, eval::Outcome::Returned(vec![0]));
    assert_eq!(
        &hooked.stdout[4..8],
        &hirsel_core_ids::launch::DESCRIBE_VERSION.to_le_bytes()
    );
    let with_hooks = hirsel_sdk::Describe::read(&hooked.stdout).unwrap();
    let [connect] = with_hooks.hooks.as_slice() else {
        panic!("expected the registered connect hook");
    };
    assert_eq!(connect.role, hirsel_sdk::HookRole::Connect);
    assert!(
        connect
            .identity
            .starts_with(b"\x03runner@1/runner_launch/connect(")
    );
    assert_eq!(connect.byte_limit, 65536);

    let [host] = with_hooks.host_entries.as_slice() else {
        panic!("expected the host-only ping entry");
    };
    assert_eq!(host.entry.name, "ping");
    assert_eq!(host.entry.args, [3, 0, 0, 0, 0, 3]);
    assert_eq!(host.entry.result, [3, 0, 0, 0, 0, 5]);
    assert_eq!((host.entry.bytes_max, host.entry.steps), (16384, 900));
    assert!(
        host.entry
            .key
            .starts_with(b"\x03runner@1/runner_launch/hub_ping(")
    );
    assert!(
        with_hooks
            .exported
            .iter()
            .all(|e| !host.entry.key.starts_with(&e.identity))
    );

    let describe = hirsel_sdk::Describe::read(&report.stdout).unwrap();
    assert_eq!(describe.digest, [7; 32]);
    assert_eq!(describe.target, "test-target");
    assert_eq!(describe.n_place, 1024 * 1024);
    assert!(describe.revision.is_empty());
    assert!(describe.tables.is_empty());
    assert!(describe.bindings.is_empty());
    assert!(describe.hooks.is_empty());

    let [compute, transact] = describe.exported.as_slice() else {
        panic!("expected a compute and a transact export");
    };
    assert_eq!(compute.kind(), hirsel_sdk::EntryKind::Compute);
    assert!(
        compute
            .identity
            .starts_with(b"\x03runner@1/runner_launch/echo(")
    );
    assert!(compute.recovery().is_none());
    assert_eq!(transact.kind(), hirsel_sdk::EntryKind::Transact);
    assert!(
        transact
            .identity
            .starts_with(b"\x03runner@1/runner_launch/transaction(")
    );
    assert!(matches!(
        transact.recovery(),
        Some(hirsel_sdk::Recovery::Recovered)
    ));

    const U64_FP: u64 = 0x8dbfb7fd6918702c;
    for export in &describe.exported {
        assert_eq!(export.args().root(), &serde_json::json!([6]));
        assert_eq!(export.args_fp(), U64_FP);
        assert!(export.revision.is_empty());
        assert!(export.binding().slots().is_empty());
    }
    assert_eq!(compute.binding().result().root(), &serde_json::json!([6]));
    assert_eq!(compute.result_fp(), U64_FP);
    assert_eq!(
        transact.binding().result().root(),
        &serde_json::json!([17, [6], [1]])
    );
    assert_eq!(transact.result_fp(), 0xebc2239a2dc21ea8);

    let projections = run_runner_launch(&product, "law_projections", 4 * 1024 * 1024, true);
    assert_eq!(projections.outcome, eval::Outcome::Returned(vec![0]));
    assert_eq!(
        &projections.stdout[4..8],
        &hirsel_core_ids::launch::DESCRIBE_VERSION.to_le_bytes()
    );
    let projected = hirsel_sdk::Describe::read(&projections.stdout).unwrap();
    let [query, event, room] = projected.exported.as_slice() else {
        panic!("expected Query, Event and Room exports");
    };
    assert_eq!(query.kind(), hirsel_sdk::EntryKind::Query);
    assert_eq!(query.reads, Some(hirsel_sdk::Reads::Follower(250)));
    assert_eq!(event.reads, None);
    assert_eq!(room.reads, None);
    assert_eq!(event.kind(), hirsel_sdk::EntryKind::Event);
    assert_eq!(room.kind(), hirsel_sdk::EntryKind::Room);
    use hirsel_sdk::binding::EntryBinding;
    let EntryBinding::Event {
        query: event_query,
        payload,
    } = event.binding()
    else {
        panic!("expected Event binding");
    };
    let EntryBinding::Room {
        query: room_query,
        room: room_binding,
    } = room.binding()
    else {
        panic!("expected Room binding");
    };
    assert_eq!(payload.root(), &serde_json::json!([6])); // u64
    assert_eq!(room_binding.state.root(), &serde_json::json!([4])); // u16
    assert_eq!(room_binding.message.root(), &serde_json::json!([5])); // u32
    assert_eq!(room_binding.peers, 3);
    let EntryBinding::Query(query_binding) = query.binding() else {
        panic!("expected Query binding");
    };
    assert_eq!(query_binding.value.root(), &serde_json::json!([4])); // u16
    assert_eq!(event_query.value.root(), &serde_json::json!([1])); // bool
    assert!(room_query.value.declarations("Grant").contains("\"Join\""));
    for (binding, name) in [
        (query_binding, "query_rows"),
        (event_query, "event_rows"),
        (room_query, "room_rows"),
    ] {
        let [slot] = binding.slots.as_slice() else {
            panic!("expected a declared table slot for {name}");
        };
        assert_eq!(slot.name, name);
        assert!(slot.kind == hirsel_sdk::SlotKind::Table);
        assert!(slot.key.is_key());
        assert_eq!(slot.key.root(), &serde_json::json!([6])); // ordered u64
        assert_eq!(slot.key_json.root(), &serde_json::json!([6])); // u64
        assert_eq!(slot.row.root(), &serde_json::json!([5])); // u32
    }
}

#[test]
fn admission_derives_serving_placement_from_the_checked_root() {
    use crate::code_admission::{NativeSemantics, admit_local, limits::control_limits};
    use hirsel_code_admission::code_store::{CodeStore, ObjectKind};
    use hirsel_core_ir::release_recipe::{Role, Serve};

    let work = tempfile::tempdir().unwrap();
    let directory = work.path();
    let code = CodeStore::new(directory.join("objects"));
    let mut options = crate::test_fixtures::native_options(
        hirsel_compiler_id::IDENTITY,
        crate::native::Backend::Cranelift,
        directory,
    );
    options.instance_limit = crate::instance_walk::DEFAULT_INSTANCE_LIMIT;
    let recipe = |request: CheckRequest, size| -> Result<_, String> {
        let entry = request.entry.clone().unwrap();
        let product = Driver::new(hirsel_compiler_id::IDENTITY)
            .check(request, &mut Meter::new(false))
            .map_err(|error| error.to_string())?;
        if !product.accepted() {
            return Err(format!("{:?}", product.diagnostics));
        }
        let reached = product
            .reachable_recipe(&entry, &options)
            .map_err(|e| e.to_string())?;
        Ok(product
            .publish_release(&entry, &reached, &options, &code, size)
            .map_err(|e| e.to_string())?
            .recipe()
            .clone())
    };
    let publish = |name, source: &str, size| {
        let path = directory.join(name);
        std::fs::create_dir(&path).unwrap();
        std::fs::write(path.join("main.hirsel"), source).unwrap();
        let mut request = runner_request(directory, None);
        std::fs::write(path.join("hirsel.hcfg"), format!(
            r#"pkg_v1.Package(name: "fixture.test/{name}", version: "1.0.0", min_hirsel: "0.4.4", charge: ChargeV1, sources: [("main.hirsel", "main")], dependencies: [])"#
        )).unwrap();
        let mut app =
            hirsel_pkg_registry::package_resolve::open_directory(&path, None, || Ok(None))
                .unwrap()
                .package;
        app.dependencies
            .extend(["std", "runner", "store"].map(package));
        let entry = DefPath::from_full(&format!("fixture.test/{name}@1/main/main")).unwrap();
        request.entry = Some(entry.clone());
        request.inputs.packages.push(app);
        recipe(request, size)
    };
    let plain = publish(
        "plain",
        include_str!("../../../core/programs/m2b/static_mut/generic.hirsel"),
        0,
    )
    .unwrap();
    let place_source = r#"
fn registration(mut r: runner.Registry[(), ()]) -> Result[(), runner.RegisterError] {
    Ok(())
}
fn schema(mut d: store.Declare) -> Result[(), store.Error] { Ok(()) }
fn serve(_c: Clock, _entry: places.ServingEntry) -> Result[(), Exit] { Ok(()) }
pub fn main(c: Clock) -> Result[(), Exit] {
    let Some(_) = runner.launch_factory(c, code.describe(registration), code.describe(schema),
        code.describe(runner.no_service), code.describe(serve))? else { return Ok(()) }
    Ok(())
}
"#;
    let place = publish("placed", place_source, 65536).unwrap();
    let nested_source = place_source.replace("pub fn main(", "fn start_place(")
        + "pub fn main(c: Clock) -> Result[(), Exit] { start_place(c) }";
    let refusal = publish("nested", &nested_source, 65536).unwrap_err();
    assert!(refusal.contains("use Place(binding)"), "{refusal}");
    assert_eq!(plain.exports[0].role, Role::Serve(Serve::Program));
    let Role::Serve(Serve::Place(binding)) = &place.exports[0].role else {
        panic!("the checked Place was published as Program")
    };
    for (name, signature) in [
        ("invalid", "_c: u64, _entry: places.ServingEntry"),
        ("missing", "_c: Clock"),
        (
            "duplicate",
            "_c: Clock, _x: places.ServingEntry, _entry: places.ServingEntry",
        ),
        ("wrong", "_c: Clock, _entry: Args"),
    ] {
        let invalid = place_source.replace("_c: Clock, _entry: places.ServingEntry", signature);
        let refusal = publish(name, &invalid, 65536).unwrap_err();
        assert!(refusal.contains("PROG-3"), "{name}: {refusal}");
    }
    let mut wrong_activation = binding.clone();
    wrong_activation.activation.address = binding.factory.address;
    let mut wrong = binding.clone();
    std::mem::swap(&mut wrong.schema, &mut wrong.factory);
    let mut stale = binding.clone();
    stale.registration.address = binding.schema.address;
    let cases = [
        (&plain, plain.exports[0].role.clone(), None),
        (
            &place,
            Role::Serve(Serve::Place(stale)),
            Some("Binding(Place identities differ from Serve root)"),
        ),
        (&place, place.exports[0].role.clone(), None),
        (
            &place,
            Role::Serve(Serve::Place(wrong_activation)),
            Some("Binding(Place identities differ from Serve root)"),
        ),
        (
            &plain,
            place.exports[0].role.clone(),
            Some("Binding(Program root carries a placement)"),
        ),
        (
            &place,
            Role::Serve(Serve::Program),
            Some("Binding(Place root recorded as Program)"),
        ),
        (
            &place,
            Role::Serve(Serve::Place(wrong)),
            Some("Binding(Place identities differ from Serve root)"),
        ),
    ];
    let mut results = Vec::new();
    for (recipe, role, expected) in cases {
        let mut recipe = recipe.clone();
        recipe.exports[0].role = role;
        let root = code.put(ObjectKind::Recipe, &recipe.encode()).unwrap().hash;
        let error = admit_local(
            hirsel_compiler_id::IDENTITY,
            &code,
            root,
            &control_limits(),
            &NativeSemantics,
        )
        .err()
        .map(|e| e.to_string());
        results.push((error, expected.map(str::to_owned)));
    }
    assert!(
        results.iter().all(|(got, expected)| got == expected),
        "{results:?}"
    );

    let crash = recipe(crash_request(directory), 524288).unwrap();
    let root = code.put(ObjectKind::Recipe, &crash.encode()).unwrap().hash;
    let verified = admit_local(
        hirsel_compiler_id::IDENTITY,
        &code,
        root,
        &control_limits(),
        &NativeSemantics,
    )
    .unwrap();
    assert_eq!(
        verified.recipe().serve().unwrap().role,
        Role::Serve(Serve::Program)
    );
}

#[test]
fn launch_kind_distinguishes_runner_clients_from_place_hosts() {
    let directory = tempfile::tempdir().unwrap();
    let product = runner_launch_fixture(directory.path(), None);
    for (name, is_place) in [("plain_http", false), ("law_main", true)] {
        let entry = DefPath::from_full(&format!("runner@1/runner_launch/{name}")).unwrap();
        let reached = product
            .reachable(
                &entry,
                crate::InstanceLimit::fixed(crate::instance_walk::DEFAULT_INSTANCE_LIMIT),
            )
            .unwrap();
        let instances = reached.require().unwrap();
        assert_eq!(product.reaches_place(instances), is_place, "{entry}");
    }
}

fn crash_request(directory: &Path) -> CheckRequest {
    use hirsel_pkg::package_manifest::Manifest;
    let core = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../core");
    let staged = directory.join("programs");
    std::fs::create_dir(&staged).unwrap();
    let packages = [
        "claim_rule",
        "store",
        "runner",
        "runner/fixtures",
        "jwtbind",
        "platform",
        "store-crash",
    ];
    std::fs::write(
        staged.join("hirsel.hcfg"),
        format!("pkg_v1.Workspace(members: {packages:?})"),
    )
    .unwrap();
    for name in packages {
        let original = core.join("programs").join(name);
        let target = staged.join(name);
        std::fs::create_dir_all(&target).unwrap();
        let manifest = original.join("hirsel.hcfg");
        let raw = std::fs::read(&manifest).unwrap();
        let package = Manifest::parse(&raw, &manifest).unwrap().package.unwrap();
        std::fs::write(target.join("hirsel.hcfg"), raw).unwrap();
        for file in package
            .sources
            .keys()
            .chain(package.test_sources.keys())
            .chain(&package.refusal_cases)
        {
            let destination = target.join(file);
            std::fs::create_dir_all(destination.parent().unwrap()).unwrap();
            std::fs::write(destination, std::fs::read(original.join(file)).unwrap()).unwrap();
        }
    }
    let app = hirsel_pkg_registry::package_resolve::open_directory(
        &staged.join("store-crash"),
        Some(directory),
        crate::installation::installed_packages,
    )
    .unwrap();
    CheckRequest::from_app(app, Some(&core), &directory.join("store")).unwrap()
}
