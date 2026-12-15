use hirsel_core_driver::prelude::*;
#[test]
fn staged_batch_rebuilds_an_object_whose_cleanup_definition_is_damaged() {
    const CLEANUP_SHAPE: &str = r#"
type Boxed { items: List[u64], tag: u8 }
fn touch_a(take b: Boxed) -> u8 { b.tag }
fn touch_b(take b: Boxed) -> u8 { b.tag }
pub fn main() -> Result[(), Exit] {
    let mut xs: List[u64] = list.new()
    list.push(mut xs, 1u64)
    let mut ys: List[u64] = list.new()
    list.push(mut ys, 2u64)
    let a = touch_a(Boxed(items: take xs, tag: 3u8))
    let b = touch_b(Boxed(items: take ys, tag: 4u8))
    Error(Exit(status: a + b))
}
"#;
    let dir = tempfile::tempdir().unwrap();
    let entry = DefPath::from_full("app@1/main/main").unwrap();
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(
            object_request(CLEANUP_SHAPE, dir.path(), "store"),
            &mut Meter::new(false),
        )
        .unwrap();
    assert!(product.accepted(), "{:?}", product.diagnostics);
    let mut options = standalone_options(Backend::Cranelift, dir.path());
    options.keep_image = false;
    product.build(&entry, &options).unwrap();
    let objects = product.emit_reachable(&entry, &options).unwrap();
    let mut owners = 0u64;
    let mut damaged_blobs = 0usize;
    for object in &objects {
        if matches!(
            object.instance.definition.0.name.as_str(),
            "touch_a" | "touch_b"
        ) {
            let count = object.put_stored_definitions(b"bad cleanup").unwrap();
            if count > 0 {
                owners += 1;
                damaged_blobs += count;
            }
        }
    }
    assert_eq!(
        owners, 2,
        "both touch_a and touch_b must import stored cleanup definitions"
    );
    assert!(damaged_blobs >= 2);
    let shared = hirsel_core_driver::native::StagedObjects::default();
    let stage = || {
        let reached = product.reachable_objects(&entry, &options).unwrap();
        product
            .stage_cranelift_objects(&entry, reached, &options, &shared)
            .unwrap()
    };
    let (first, second) = (stage(), stage());
    drop(product);
    shared.pre_emit_and_release(&[&first, &second]).unwrap();
    for (staged, min_refused) in [(first, owners), (second, 0)] {
        let built = staged
            .build()
            .expect("damaged cleanup definitions are rebuilt, not a stopped link");
        if min_refused > 0 {
            assert!(
                built.reach.objects_refused >= min_refused,
                "expected at least {min_refused} refused owners, got {}",
                built.reach.objects_refused
            );
        } else {
            assert_eq!(built.reach.objects_refused, 0);
        }
        assert_eq!(
            Command::new(&built.executable).status().unwrap().code(),
            Some(7)
        );
    }
}

#[test]
fn staged_cranelift_link_reads_objects_published_before_a_concurrent_flip() {
    let dir = tempfile::tempdir().unwrap();
    let entry = DefPath::from_full("app@1/main/main").unwrap();
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(
            object_request(SHAPE, dir.path(), "store"),
            &mut Meter::new(false),
        )
        .unwrap();
    assert!(product.accepted(), "{:?}", product.diagnostics);
    let options = standalone_options(Backend::Cranelift, dir.path());
    let reached = product.reachable_objects(&entry, &options).unwrap();
    let shared = hirsel_core_driver::native::StagedObjects::default();
    let staged = product
        .stage_cranelift_objects(&entry, reached, &options, &shared)
        .unwrap();
    drop(product);
    let packs = options.cas.join("packs");
    let generations: Vec<u64> = std::fs::read_dir(&packs)
        .unwrap()
        .filter_map(|row| {
            row.unwrap()
                .file_name()
                .to_str()?
                .strip_prefix('g')?
                .parse()
                .ok()
        })
        .collect();
    let newest = *generations.iter().max().expect("staging published a pack");
    std::fs::create_dir_all(packs.join(format!("g{}", newest + 1))).unwrap();
    std::fs::create_dir_all(packs.join(format!("g{}", newest + 2))).unwrap();
    for generation in generations {
        std::fs::remove_dir_all(packs.join(format!("g{generation}"))).unwrap();
    }
    let built = staged
        .build()
        .expect("a staged Cranelift link reads what its own staging published");
    assert_eq!(
        Command::new(&built.executable).status().unwrap().code(),
        Some(7)
    );
}

#[test]
fn grouped_native_laws_share_derivations_and_bound_pack_listings() {
    let dir = tempfile::tempdir().unwrap();
    let mut lib = String::new();
    let mut body = String::from("pub fn apply(x: u64) -> u64 {\n    let v0 = x\n");
    for i in 1..=48 {
        lib.push_str(&format!(
            "fn step{i}[T](take x: T) -> T {{ let _: List[Inline[String, {i}]] = list.with_capacity(1); x }}\n"
        ));
        body.push_str(&format!("    let v{i} = step{i}(v{})\n", i - 1));
    }
    lib.push_str(&body);
    lib.push_str("    v48\n}\n");
    let app = r#"
@test
fn left() -> Result[(), ()] { if lib.api.apply(3) == 3 { Ok(()) } else { Error(()) } }
@test
fn right() -> Result[(), ()] { if lib.api.apply(4) == 3 { Ok(()) } else { Error(()) } }
"#;
    let mut request = library_request(app, &lib, &core_sources(), dir.path(), "store");
    request.entry = None;
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(request, &mut Meter::new(false))
        .unwrap();
    assert!(product.accepted(), "{:?}", product.diagnostics);
    let options = standalone_options(Backend::Cranelift, dir.path());
    let store = Store::cas(&options.cas).unwrap();
    let shared = hirsel_core_driver::native::StagedObjects::default();
    let stage = |name: &str, fresh| {
        let entry = DefPath::from_full(&format!("app@1/main/{name}")).unwrap();
        let before = store.pack_listings();
        let reached = product.reachable_objects(&entry, &options).unwrap();
        assert_eq!(reached.require().unwrap().len(), 50);
        assert_eq!(reached.materialized.rows_len(), fresh);
        let walked = store.pack_listings();
        assert!(
            walked - before <= 4,
            "{name} reach listed {} times",
            walked - before
        );
        let build = product
            .stage_cranelift_objects(&entry, reached, &options, &shared)
            .unwrap();
        let listings = store.pack_listings() - walked;
        assert!(listings <= 4, "{name} staging listed {listings} times");
        build
    };
    let left = stage("left", 50);
    let right = stage("right", 1);
    drop(product);
    shared.pre_emit_and_release(&[&left, &right]).unwrap();
    for (build, code) in [(left, 0), (right, 1)] {
        let built = build.build().unwrap();
        let output = Command::new(&built.executable).output().unwrap();
        assert_eq!(output.status.code(), Some(code), "{output:?}");
    }
}

#[test]
fn shared_result_contracts_bind_to_each_callers_local_slots() {
    use hirsel_meter::law_report;

    let dir = tempfile::tempdir().unwrap();
    let mut source = String::from(
        "type Pair { a: u64, b: u64 }\n\
         fn keep(take p: Pair) -> Pair { p }\n\
         fn plus(x: u64) -> u64 { x + 1u64 }\n",
    );
    let mut previous = String::from("keep");
    for i in 0..8 {
        source.push_str(&format!(
            "fn relay{i}(take p: Pair) -> Pair {{ {previous}(take p) }}\n"
        ));
        previous = format!("relay{i}");
    }
    let mut main = String::from("pub fn main() -> Result[(), Exit] {\n");
    for i in 0..64 {
        let value = if i % 2 == 0 { "x" } else { "plus(x)" };
        source.push_str(&format!(
            "fn row{i}(x: u64) -> u64 {{ let p = relay7(Pair(a: {value}, b: 5u64)); let q = keep(take p); q.a + q.b }}\n"
        ));
        main.push_str(&format!(
            "    assert(row{i}({i}u64) == {}u64)\n",
            i + i % 2 + 5
        ));
    }
    source.push_str(&main);
    source.push_str("    Ok(())\n}\n");
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(
            object_request(&source, dir.path(), "store"),
            &mut Meter::new(false),
        )
        .unwrap();
    assert!(product.accepted(), "{:?}", product.diagnostics);
    let options = standalone_options(Backend::Cranelift, dir.path());
    let entry = DefPath::from_full("app@1/main/main").unwrap();
    let log = tempfile::NamedTempFile::new().unwrap();
    let reached = hirsel_guard::with_one_job(|| {
        let report = law_report::Report::open(log.path()).unwrap();
        let _scope = law_report::enter(Some(report));
        let _span = law_report::span("compile_check");
        product.reachable_objects(&entry, &options).unwrap()
    });
    let count = reached.require().unwrap().len();
    assert_eq!(count, 75);
    let report = std::fs::read_to_string(log.path()).unwrap();
    let record: serde_json::Value = serde_json::from_str(report.lines().last().unwrap()).unwrap();
    let hits = record["store"]["hit"]["count"].as_u64().unwrap();
    assert!(
        (75..=150).contains(&hits),
        "{hits} reads for {count} instances"
    );
    let shared = hirsel_core_driver::native::StagedObjects::default();
    let staged = product
        .stage_cranelift_objects(&entry, reached, &options, &shared)
        .unwrap();
    shared.pre_emit_and_release(&[&staged]).unwrap();
    let built = staged.build().unwrap();
    assert!(Command::new(built.executable).status().unwrap().success());
}
