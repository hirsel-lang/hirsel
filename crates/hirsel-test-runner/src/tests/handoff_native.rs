struct CaptureReporter(std::sync::Mutex<Vec<serde_json::Value>>);
impl crate::test_run::session::Reporter for CaptureReporter {
    fn coverage(&self, _: Vec<u8>) -> std::io::Result<Vec<u8>> {
        unreachable!("fixture does not request coverage")
    }
    fn outcome(
        &self,
        _: &crate::test_run::TestOutcome,
        _: bool,
        _: Option<f64>,
        _: &str,
        _: &str,
        _: &str,
        _: &str,
        _: &str,
    ) {
    }
    fn stopped(&self, _: &str, _: &NativeStop, _: &str) {}
    fn not_run(&self, _: &str) {}
    fn finish(
        &self,
        _: bool,
        _: i32,
        _: &crate::test_run::session::Summary,
        rows: &[serde_json::Value],
        _: Option<&crate::coverage::Report>,
        _: Option<&crate::test_run::Reach>,
        _: Option<&crate::test_run::DirRebindings>,
        _: Option<&hirsel_core_driver::remote::RemoteStatus>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        *self.0.lock().unwrap() = rows.to_vec();
        Ok(())
    }
}

#[test]
fn llvm_dev_test_session_drops_check_product_before_assembly() {
    use crate::test_run::{Engine, Prepare, Repro, Runner, TestCache, TestSession};
    use std::num::NonZeroUsize;
    use std::sync::{Arc, Mutex};

    static REPORTER: std::sync::LazyLock<CaptureReporter> =
        std::sync::LazyLock::new(|| CaptureReporter(Mutex::new(Vec::new())));

    const SOURCE: &str = r#"
fn id[T](take x: T) -> T { x }
@test
fn other() -> Result[(), ()] { if id(7u64) == 7u64 { Ok(()) } else { Error(()) } }
@test
fn adds() -> Result[(), ()] {
    if id(2u64) + id(3u64) == 5u64 { Ok(()) } else { Error(()) }
}
"#;

    let dir = tempfile::tempdir().unwrap();
    let test = DefPath::from_full("app@1/main/adds").unwrap();
    let cache = TestCache::open(&dir.path().join("test-cache")).unwrap();
    let check = || {
        let product = Driver::new(hirsel_compiler_id::IDENTITY)
            .check(prog4_request(SOURCE, dir.path()), &mut Meter::new(false))
            .unwrap();
        assert!(
            product.accepted(),
            "{:?} {:?}",
            product.diagnostics,
            product.incomplete
        );
        product
    };
    let make_prepare = |product: Arc<CheckProduct>,
                        options: NativeOptions,
                        engines: Vec<Engine>,
                        use_cache: bool| Prepare {
        reporter: &*REPORTER,
        product,
        options,
        runs: hirsel_pkg::package_dir::TestRuns::given(1 << 20, Default::default()),
        rebound: None,
        compiler_args: Vec::new(),
        instances: vec![(test.clone(), None)],
        engines,
        repro: Repro::default(),
        fail_fast: false,
        outputs: None,
        failures: None,
        refusals: Vec::new(),
        owner: None,
        narrowed: true,
        explain: false,
        corpus: None,
        corpus_requested: false,
        cache: use_cache.then(|| cache.clone()),
        replay: false,
        replay_tape: None,
        laws: false,
        debug: None,
        member: None,
        rerun: false,
        coverage: None,
        jobs: NonZeroUsize::new(1).unwrap(),
        timeout: None,
        runner: Runner::Native,
        plain_runtime: None,
        expect_verdict: None,
        doc_locations: None,
        json: true,
        meter: Meter::new(false),
        metrics: None,
        output: None,
    };

    let product = check();
    let weak = Arc::downgrade(&product);
    let mut llvm_opts = native_options(Backend::Llvm, dir.path());
    llvm_opts.codegen = hirsel_core_ids::CodegenProfile::Dev;
    let mut batch = make_prepare(
        product,
        llvm_opts.clone(),
        vec![Engine::Native(Backend::Llvm)],
        true,
    );
    let other = DefPath::from_full("app@1/main/other").unwrap();
    batch.instances.push((other, None));
    let session = TestSession::prepare(batch);
    assert!(
        !session.holds_product(),
        "LLVM dev TestSession must hand off and drop CheckProduct"
    );
    assert!(
        weak.upgrade().is_none(),
        "LLVM dev TestSession must release the last Arc<CheckProduct> before assembly"
    );
    assert_eq!(session.conclude().unwrap(), 0);
    let rows = REPORTER.0.lock().unwrap().clone();
    assert_eq!(rows.len(), 2);
    assert!(
        rows.iter()
            .all(|row| row["passed"] == true && row["source"] == "executed"),
        "{rows:?}"
    );

    let mut release = llvm_opts.clone();
    release.codegen = hirsel_core_ids::CodegenProfile::Speed;
    release.cas = dir.path().join("release-cas");
    let cache_packs = release.cas.join("packs");
    let mut batch = make_prepare(check(), release, vec![Engine::Native(Backend::Llvm)], false);
    let other = DefPath::from_full("app@1/main/other").unwrap();
    batch.instances.push((other, None));
    let session = TestSession::prepare(batch);
    assert!(!session.holds_product());
    std::fs::rename(cache_packs, dir.path().join("collected-packs")).unwrap();
    assert_eq!(session.conclude().unwrap(), 0);
    let rows = REPORTER.0.lock().unwrap().clone();
    assert_eq!(rows.len(), 2);
    assert!(
        rows.iter()
            .all(|row| row["source"] == "executed" && row["passed"] == true),
        "{rows:?}"
    );

    let law = PackageLaw::new();
    let driver = hirsel_native_fixtures::ClosedTestDriver::install(&law);
    law.manifest(
        "app",
        "local/app",
        "1.0.0",
        r#"sources: [("main.hirsel", "main")], dependencies: [],
tests: Some(Tests(sources: [], root_limit: Some(1048576), grants: [], runs: [])),"#,
    );
    law.write("app/main.hirsel", SOURCE);
    let cli_cache = law.path("llvm-dev-cache");
    for expected_source in ["executed", "cached"] {
        let (status, stdout, stderr) = driver.run(
            &law,
            &[
                "test",
                "app",
                "--backend",
                "llvm",
                "--test-cache",
                cli_cache.to_str().unwrap(),
                "--json",
            ],
        );
        assert_eq!(status, Some(0), "{stdout}\n{stderr}");
        let report = serde_json::from_str::<serde_json::Value>(&stdout).unwrap()["result"].take();
        let row = &report["tests"][0];
        assert_eq!(row["passed"], true, "{report}");
        assert_eq!(row["source"], expected_source, "{report}");
    }

    let mut shared = make_prepare(
        check(),
        llvm_opts.clone(),
        vec![Engine::Native(Backend::Llvm)],
        false,
    );
    shared.output = Some(Store::cas(&llvm_opts.cas).unwrap().scratch().unwrap());
    shared
        .instances
        .push((DefPath::from_full("app@1/main/other").unwrap(), None));
    shared.timeout = Some(std::time::Duration::from_secs(3));
    let session = TestSession::prepare(shared);
    let units = session.units();
    let second = units.step(1, None).unwrap();
    let first = units.step(0, None).unwrap();
    assert_eq!(first.image, second.image);
    assert_ne!(first.args, second.args);
    for args in [
        vec![],
        vec!["00000002"],
        vec!["invalid!"],
        vec!["00000000", "extra"],
    ] {
        let run = std::process::Command::new(first.image.as_ref().unwrap())
            .args(args)
            .output()
            .unwrap();
        assert_eq!(run.status.code(), Some(102));
    }
    for (index, launch) in [first, second].into_iter().enumerate() {
        assert_eq!(launch.memory_budget, 1 << 20);
        assert_eq!(launch.timeout, Some(std::time::Duration::from_secs(3)));
        assert!(units.step(index, Some(Ok(launch.run().unwrap()))).is_none());
    }
    assert_eq!(session.finish().unwrap(), 0);

    let product = check();
    let weak = Arc::downgrade(&product);
    let cranelift_session = TestSession::prepare(make_prepare(
        product,
        native_options(Backend::Cranelift, dir.path()),
        vec![Engine::Native(Backend::Cranelift)],
        false,
    ));
    assert!(
        !cranelift_session.holds_product(),
        "Cranelift-only session must stage and drop CheckProduct before linking"
    );
    assert!(
        weak.upgrade().is_none(),
        "Cranelift-only session must release the last Arc<CheckProduct> before linking"
    );
    assert_eq!(cranelift_session.conclude().unwrap(), 0);

    let product = check();
    let weak = Arc::downgrade(&product);
    let mut mixed_opts = native_options(Backend::Cranelift, dir.path());
    mixed_opts.output = dir.path().join("mixed");
    std::fs::create_dir_all(&mixed_opts.output).unwrap();
    let session = TestSession::prepare(make_prepare(
        product,
        mixed_opts,
        vec![
            Engine::Native(Backend::Cranelift),
            Engine::Native(Backend::Llvm),
        ],
        false,
    ));
    assert!(
        !session.holds_product(),
        "mixed Cranelift+LLVM session must stage and drop CheckProduct before linking"
    );
    assert!(
        weak.upgrade().is_none(),
        "mixed Cranelift+LLVM session must release the last Arc<CheckProduct> before linking"
    );
    let code = session.conclude().unwrap();
    let rows = REPORTER.0.lock().unwrap().clone();
    assert_eq!(code, 0, "{rows:?}");
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|row| row["passed"] == true), "{rows:?}");

    let product = check();
    let eval_session = TestSession::prepare(make_prepare(
        product,
        native_options(Backend::Cranelift, dir.path()),
        vec![Engine::Eval],
        false,
    ));
    assert!(
        eval_session.holds_product(),
        "eval session retains CheckProduct for in-process evaluation"
    );
    assert_eq!(eval_session.conclude().unwrap(), 0);

    let product = check();
    let weak = Arc::downgrade(&product);
    let staged = crate::test_run::link_only::stage(
        &product,
        &llvm_opts,
        &hirsel_pkg::package_dir::TestRuns::given(1 << 20, Default::default()),
        std::slice::from_ref(&test),
    )
    .pop()
    .unwrap()
    .unwrap();
    drop(product);
    assert!(
        weak.upgrade().is_none(),
        "link_only::stage for LLVM dev must not retain CheckProduct"
    );
    staged.link().unwrap();
}

#[test]
fn cranelift_j2_staged_links_survive_cache_generation_flip() {
    use crate::test_run::{
        Engine, Prepare, Repro, Runner, TestOutcome, TestSession, session::Reporter,
    };
    use std::num::NonZeroUsize;
    use std::sync::{Arc, Mutex};

    struct CaptureReporter(Mutex<Vec<serde_json::Value>>);
    impl Reporter for CaptureReporter {
        fn coverage(&self, _: Vec<u8>) -> std::io::Result<Vec<u8>> {
            unreachable!("fixture does not request coverage")
        }
        fn outcome(
            &self,
            _: &TestOutcome,
            _: bool,
            _: Option<f64>,
            _: &str,
            _: &str,
            _: &str,
            _: &str,
            _: &str,
        ) {
        }
        fn stopped(&self, _: &str, _: &NativeStop, _: &str) {}
        fn not_run(&self, _: &str) {}
        fn finish(
            &self,
            _: bool,
            _: i32,
            _: &crate::test_run::session::Summary,
            rows: &[serde_json::Value],
            _: Option<&crate::coverage::Report>,
            _: Option<&crate::test_run::Reach>,
            _: Option<&crate::test_run::DirRebindings>,
            _: Option<&hirsel_core_driver::remote::RemoteStatus>,
        ) -> Result<(), Box<dyn std::error::Error>> {
            *self.0.lock().unwrap() = rows.to_vec();
            Ok(())
        }
    }

    static REPORTER: std::sync::LazyLock<CaptureReporter> =
        std::sync::LazyLock::new(|| CaptureReporter(Mutex::new(Vec::new())));

    const SOURCE: &str = r#"
fn id[T](take x: T) -> T { x }
@test
fn t1() -> Result[(), ()] { if id(1u64) + id(1u64) == 2u64 { Ok(()) } else { Error(()) } }
@test
fn t2() -> Result[(), ()] { if id(2u64) + id(2u64) == 4u64 { Ok(()) } else { Error(()) } }
@test
fn t3() -> Result[(), ()] { if id(3u64) + id(3u64) == 6u64 { Ok(()) } else { Error(()) } }
@test
fn t4() -> Result[(), ()] { if id(4u64) + id(4u64) == 8u64 { Ok(()) } else { Error(()) } }
@test
fn t5() -> Result[(), ()] { if id(5u64) + id(5u64) == 10u64 { Ok(()) } else { Error(()) } }
@test
fn t6() -> Result[(), ()] { if id(6u64) + id(6u64) == 12u64 { Ok(()) } else { Error(()) } }
"#;
    const SOURCE_EDITED: &str = r#"
fn id[T](take x: T) -> T { x }
@test
fn t1() -> Result[(), ()] { if id(1u64) + id(2u64) == 3u64 { Ok(()) } else { Error(()) } }
@test
fn t2() -> Result[(), ()] { if id(2u64) + id(2u64) == 4u64 { Ok(()) } else { Error(()) } }
@test
fn t3() -> Result[(), ()] { if id(3u64) + id(3u64) == 6u64 { Ok(()) } else { Error(()) } }
@test
fn t4() -> Result[(), ()] { if id(4u64) + id(4u64) == 8u64 { Ok(()) } else { Error(()) } }
@test
fn t5() -> Result[(), ()] { if id(5u64) + id(5u64) == 10u64 { Ok(()) } else { Error(()) } }
@test
fn t6() -> Result[(), ()] { if id(6u64) + id(6u64) == 12u64 { Ok(()) } else { Error(()) } }
"#;

    let dir = tempfile::tempdir().unwrap();
    let tests: Vec<DefPath> = (1..=6)
        .map(|i| DefPath::from_full(&format!("app@1/main/t{i}")).unwrap())
        .collect();
    let check = |source: &str| {
        let product = Driver::new(hirsel_compiler_id::IDENTITY)
            .check(prog4_request(source, dir.path()), &mut Meter::new(false))
            .unwrap();
        assert!(
            product.accepted(),
            "{:?} {:?}",
            product.diagnostics,
            product.incomplete
        );
        product
    };
    let mut opts = native_options(Backend::Cranelift, dir.path());
    opts.cas = dir.path().join("flip-cas");

    let make_prepare = |product: Arc<CheckProduct>, jobs: usize| Prepare {
        reporter: &*REPORTER,
        product,
        options: opts.clone(),
        runs: hirsel_pkg::package_dir::TestRuns::given(1 << 20, Default::default()),
        rebound: None,
        compiler_args: Vec::new(),
        instances: tests.iter().cloned().map(|t| (t, None)).collect(),
        engines: vec![Engine::Native(Backend::Cranelift)],
        repro: Repro::default(),
        fail_fast: false,
        outputs: None,
        failures: None,
        refusals: Vec::new(),
        owner: None,
        narrowed: true,
        explain: false,
        corpus: None,
        corpus_requested: false,
        cache: None,
        replay: false,
        replay_tape: None,
        laws: false,
        debug: None,
        member: None,
        rerun: true,
        coverage: None,
        jobs: NonZeroUsize::new(jobs).unwrap(),
        timeout: None,
        runner: Runner::Native,
        plain_runtime: None,
        expect_verdict: None,
        doc_locations: None,
        json: true,
        meter: Meter::new(false),
        metrics: None,
        output: None,
    };

    let mut warm_first = make_prepare(check(SOURCE), 2);
    warm_first.instances.truncate(3);
    assert_eq!(TestSession::prepare(warm_first).conclude().unwrap(), 0);
    hirsel_store::commit_all().unwrap();
    let warm_rest = TestSession::prepare(make_prepare(check(SOURCE), 2));
    assert_eq!(warm_rest.conclude().unwrap(), 0);
    hirsel_store::commit_all().unwrap();
    let packs_root = opts.cas.join("packs");
    assert!(packs_root.join("g0").is_dir(), "warm run populates g0");

    let product = check(SOURCE_EDITED);
    let weak = Arc::downgrade(&product);
    let session = TestSession::prepare(make_prepare(product, 2));
    assert!(
        !session.holds_product(),
        "Cranelift -j2 session must stage and drop CheckProduct before linking"
    );
    assert!(
        weak.upgrade().is_none(),
        "Cranelift -j2 session must release the last Arc<CheckProduct> before linking"
    );

    std::fs::create_dir_all(packs_root.join("g1")).unwrap();
    std::fs::create_dir_all(packs_root.join("g2")).unwrap();
    std::fs::remove_dir_all(packs_root.join("g0")).unwrap();
    let store = hirsel_core_driver::Store::cas(&opts.cas).unwrap();
    let _ = store
        .get(hirsel_core_ids::ContentHash::of_bytes(
            b"hirsel.test.flip-relist",
        ))
        .unwrap();

    let code = session.conclude().unwrap();
    let rows = REPORTER.0.lock().unwrap().clone();
    assert_eq!(
        code, 0,
        "expected all -j2 laws to pass after flip: {rows:?}"
    );
    assert_eq!(rows.len(), 6);
    assert!(
        rows.iter().all(|row| row["passed"] == true),
        "all -j2 laws must pass without cache-changed failure: {rows:?}"
    );
}

#[test]
fn shared_harness_keeps_test_grants_limits_and_verdicts_separate() {
    let law = PackageLaw::new();
    let driver = hirsel_native_fixtures::ClosedTestDriver::install(&law);
    law.manifest(
        "app",
        "local/app",
        "1.0.0",
        r#"sources: [("main.hirsel", "main")], dependencies: [],
tests: Some(Tests(sources: [], root_limit: Some(1048576), grants: [], runs: [
    ("local/app@1/main/tiny", TestRun(root_limit: Some(288))),
    ("local/app@1/main/writes", TestRun(grant_change: Some(ReplaceAll([Stdout])))),
])),"#,
    );
    law.write(
        "app/main.hirsel",
        r#"
@test
fn spins() -> Result[(), ()] {
    let mut n: u64 = 0
    while n != 1u64 { n = int.wrapping_add(n, 2u64) }
    Ok(())
}
@test
fn exits() -> Result[(), Exit] { Error(Exit(status: 7)) }
@test
fn raises() -> Result[(), ()] { fail("one failure") }
@test
fn normal() -> Result[(), ()] { let _: Bytes = list.with_capacity(8u64); Ok(()) }
@test
fn tiny() -> Result[(), ()] { let _: Bytes = list.with_capacity(8u64); Ok(()) }
@test
fn writes(out: Stdout) -> Result[(), ()] waits {
    result.unwrap(stdout.write(out, "granted"))
    Ok(())
}
"#,
    );
    for mode in [
        vec!["--backend", "cranelift"],
        vec!["--backend", "llvm"],
        vec!["--release"],
    ] {
        let mut args = vec!["test", "app", "--test-timeout", "1", "--json", "--rerun"];
        args.extend(mode);
        let (status, stdout, stderr) = driver.run(&law, &args);
        assert_eq!(status, Some(1), "{args:?} {stdout} {stderr}");
        let report = serde_json::from_str::<serde_json::Value>(&stdout).unwrap()["result"].take();
        assert_eq!(
            stderr.matches("shared harness for 4 tests").count(),
            1,
            "{stderr} {report}"
        );
        let rows = report["tests"].as_array().unwrap();
        assert_eq!(rows.len(), 6, "{report}");
        let row = |name: &str| {
            rows.iter()
                .find(|row| row["definition"] == format!("local/app@1/main/{name}"))
                .unwrap()
        };
        assert!(
            rows.iter().all(|row| row["source"] == "executed"),
            "{report}"
        );
        assert_eq!(row("exits")["status"], 7, "{report}");
        assert_eq!(
            row("raises")["failure"]["detail"],
            "one failure",
            "{report}"
        );
        assert_eq!(row("spins")["timed_out"], true, "{report}");
        assert_eq!(row("normal")["passed"], true, "{report}");
        assert_eq!(row("tiny")["status"], 101, "{report}");
        assert_eq!(row("tiny")["failure"]["kind"], "Capacity", "{report}");
        assert_eq!(row("writes")["stdout"], "granted", "{report}");
        assert_eq!(row("writes")["passed"], true, "{report}");
    }

    check_shared_exec_harness(&law);
}

fn check_shared_exec_harness(law: &PackageLaw) {
    use crate::test_run::{Engine, Prepare, Repro, Runner, TestSession};
    use hirsel_pkg::{
        package_content::archive_digest,
        package_dir::{Grants, TestRuns},
        package_manifest::Manifest,
    };

    let (supervisor_status, terminal_status) = match hirsel_core_driver::host::HOST_TARGET.os() {
        hirsel_core_layout::Os::Linux => (102, 102),
        hirsel_core_layout::Os::Macos => (2, 127),
        hirsel_core_layout::Os::Ios => return,
    };
    let image = std::fs::canonicalize("/bin/test").unwrap();
    let pin = hirsel_core_ids::hex::encode(&archive_digest(&std::fs::read(&image).unwrap()));
    let work = law.dir.path();
    let profile = format!(
        r#"Profile(image: {image:?}, sha256: "{pin}", argv0: "test", args: [[Lit("!"), Lit("-t"), Lit("0")], [Lit("-t"), Lit("0")]], env: [], dirs: [("work", {work:?})], terminal: true)"#
    );
    law.write(
        "exec profiles.hcfg",
        format!(r#"exec_v1.Policy(profiles: [("left", {profile}), ("right", {profile})])"#),
    );
    let policy = law.path("exec profiles.hcfg");
    law.manifest(
        "exec",
        "local/exec",
        "1.0.0",
        &format!(
            r#"sources: [("main.hirsel", "main")], dependencies: [],
tests: Some(Tests(sources: [], root_limit: Some(1048576),
    grants: [Stdout, Exec(policy: {policy:?}, profiles: ["left"])],
    runs: [("local/exec@1/main/right", TestRun(grant_change: Some(ReplaceAll([
        Stdout, Exec(policy: {policy:?}, profiles: ["right"])
    ]))))])),"#
        ),
    );
    let manifest = law.path("exec/hirsel.hcfg");
    let config = Manifest::parse(&std::fs::read(&manifest).unwrap(), &manifest)
        .unwrap()
        .package
        .unwrap()
        .tests
        .unwrap();
    let runs = TestRuns::from_config(&config, &manifest).unwrap();
    let mut request = prog4_request(
        r#"
fn launch(program: String, terminal: bool) -> Launch {
    let mut words: List[Bytes] = list.new()
    if !terminal { list.push(mut words, string.into_bytes("!")) }
    list.push(mut words, string.into_bytes("-t"))
    list.push(mut words, string.into_bytes("0"))
    let io = if terminal {
        Terminal(size: TermSize(cols: 80, rows: 24))
    } else {
        Streams(stdin: Discard, stdout: Discard, stderr: Discard)
    }
    Launch(program: clone(program), args: take words, env: list.new(), dir: "work", path: "", io: io)
}
fn run(e: Exec, own: String, other: String, terminal: bool) waits {
    let Spawned(proc, input, output, _) = result.unwrap(exec.spawn(e, launch(own, terminal)))
    let mut child = take proc
    match exec.wait(mut child, Never) {
        Ok(Exited(0)) => (),
        _ => fail("approved child failed"),
    }
    let _ = take child
    let _ = take input
    let _ = take output
    match exec.spawn(e, launch(other, terminal)) {
        Error(Denied) => (),
        _ => fail("unexpected Exec grant"),
    }
}
fn check(e: Exec, out: Stdout, own: String, other: String, marker: String) waits {
    run(e, own, other, false)
    run(e, own, other, true)
    result.unwrap(stdout.write(out, marker))
}
@test
fn left_a(e: Exec, out: Stdout) waits { check(e, out, "left", "right", "a") }
@test
fn left_b(e: Exec, out: Stdout) waits { check(e, out, "left", "right", "b") }
@test
fn right(e: Exec, out: Stdout) waits { check(e, out, "right", "left", "c") }
"#,
        work,
    );
    request.inputs.packages[0].package = hirsel_core_ids::PackageId::v1("local/exec");
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(request, &mut Meter::new(false))
        .unwrap();
    assert!(product.accepted(), "{:?}", product.diagnostics);
    let names = ["left_a", "left_b", "right"];
    let instances = names
        .map(|name| {
            (
                DefPath::from_full(&format!("local/exec@1/main/{name}")).unwrap(),
                None,
            )
        })
        .into();
    let mut approvals = Grants::default();
    for profile in ["left", "right"] {
        approvals
            .grant(&format!("Exec={} {profile}", policy.display()))
            .unwrap();
    }
    let mut options = native_options(Backend::Cranelift, work);
    options.apply_grants(&approvals);
    let output = Store::cas(&options.cas).unwrap().scratch().unwrap();
    static REPORTER: std::sync::LazyLock<CaptureReporter> =
        std::sync::LazyLock::new(|| CaptureReporter(std::sync::Mutex::new(Vec::new())));
    let session = TestSession::prepare(Prepare {
        reporter: &*REPORTER,
        product,
        options,
        runs,
        rebound: None,
        compiler_args: Vec::new(),
        instances,
        engines: vec![Engine::Native(Backend::Cranelift)],
        repro: Repro::default(),
        fail_fast: false,
        outputs: None,
        failures: None,
        refusals: Vec::new(),
        owner: None,
        narrowed: true,
        explain: false,
        corpus: None,
        corpus_requested: false,
        cache: None,
        replay: false,
        replay_tape: None,
        laws: false,
        debug: None,
        member: None,
        rerun: true,
        coverage: None,
        jobs: std::num::NonZeroUsize::new(1).unwrap(),
        timeout: Some(std::time::Duration::from_secs(3)),
        runner: Runner::Native,
        plain_runtime: None,
        expect_verdict: None,
        doc_locations: None,
        json: true,
        meter: Meter::new(false),
        metrics: None,
        output: Some(output),
    });
    let units = session.units();
    let [first, second, other] = [0, 1, 2].map(|i| units.step(i, None).unwrap());
    assert_eq!(first.image, second.image);
    assert_ne!(first.image, other.image);
    let [.., selector, approval] = first.args.as_slice() else {
        panic!("missing shared launch arguments: {:?}", first.args)
    };
    let [.., second_selector, second_approval] = second.args.as_slice() else {
        panic!("missing shared launch arguments: {:?}", second.args)
    };
    assert_ne!(selector, second_selector);
    assert_eq!(approval, second_approval);
    let image = first.image.clone().unwrap();
    let selector = selector.to_str().unwrap().to_owned();
    let approval = approval.to_str().unwrap().to_owned();
    let wrong_approval = other.args.last().unwrap().to_str().unwrap().to_owned();
    for (index, launch) in [first, second, other].into_iter().enumerate() {
        assert!(units.step(index, Some(Ok(launch.run().unwrap()))).is_none());
    }
    let code = session.finish().unwrap();
    let rows = REPORTER.0.lock().unwrap();
    assert_eq!(code, 0, "{rows:?}");
    assert_eq!(rows.len(), 3, "{rows:?}");
    for (name, marker) in names.into_iter().zip(["a", "b", "c"]) {
        let row = rows
            .iter()
            .find(|row| row["definition"] == format!("local/exec@1/main/{name}"))
            .unwrap();
        assert_eq!(row["source"], "executed", "{row}");
        assert_eq!(row["stdout"], marker, "{row}");
    }
    let (selector, approval, wrong_approval) = (
        selector.as_str(),
        approval.as_str(),
        wrong_approval.as_str(),
    );
    let refuse = |args: &[&str], status| {
        let run = Runner::Native
            .test_command(&image)
            .unwrap()
            .args(args)
            .output()
            .unwrap();
        assert_eq!(run.status.code(), Some(status), "{args:?} {run:?}");
        assert!(run.stdout.is_empty() && run.stderr.is_empty(), "{run:?}");
    };
    refuse(&[selector, approval, "extra"], 102);
    refuse(&[selector, approval, wrong_approval], 102);
    refuse(&["00000002", approval], 102);
    refuse(&[selector, wrong_approval], 102);
    refuse(&[selector], 102);
    refuse(&["--hirsel-exec-supervisor", approval], 102);
    refuse(&[selector, "--hirsel-exec-terminal"], 102);
    refuse(&["--hirsel-exec-supervisor"], supervisor_status);
    refuse(
        &["--hirsel-exec-terminal", "/bin/test", "test", "x"],
        terminal_status,
    );
}

#[test]
fn shared_native_tests_fit_a_bounded_descriptor_table() {
    use std::os::unix::process::CommandExt;

    let law = PackageLaw::new();
    let driver = hirsel_native_fixtures::ClosedTestDriver::install(&law);
    law.manifest(
        "app",
        "local/app",
        "1.0.0",
        r#"sources: [("main.hirsel", "main")], dependencies: [],
tests: Some(Tests(sources: [], root_limit: Some(1048576), grants: [], runs: [])),"#,
    );
    let mut source = String::from("fn id[T](take x: T) -> T { x }\n");
    for i in 0..96 {
        source.push_str(&format!(
            "@test\nfn check{i}() -> Result[(), ()] {{ assert(id({i}u64) == {i}u64); Ok(()) }}\n"
        ));
    }
    law.write("app/main.hirsel", &source);
    let mut command = std::process::Command::new(driver.executable());
    command
        .args(law.request_args(
            &["test", "app", "--backend", "cranelift", "--json"],
            "packages",
        ))
        .current_dir(law.dir.path())
        .env("XDG_CACHE_HOME", law.path("cache"))
        .env("HIRSEL_NO_RESIDENT", "1")
        .env_remove("LD_LIBRARY_PATH");
    // SAFETY: setrlimit is async-signal-safe and affects only this child.
    unsafe {
        command.pre_exec(|| {
            let limit = libc::rlimit {
                rlim_cur: 192,
                rlim_max: 192,
            };
            if libc::setrlimit(libc::RLIMIT_NOFILE, &limit) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let output = command.output().unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "{stderr} {}",
        String::from_utf8_lossy(&output.stdout)
    );
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let rows = report["result"]["tests"].as_array().unwrap();
    assert_eq!(rows.len(), 96);
    assert!(
        rows.iter()
            .all(|row| row["source"] == "executed" && row["passed"] == true)
    );
    assert_eq!(
        stderr.matches("shared harness for 96 tests").count(),
        1,
        "{stderr}"
    );
}
