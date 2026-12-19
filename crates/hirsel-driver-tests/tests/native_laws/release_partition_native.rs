#[test]
fn tenant_assembly_memory_phases() {
    use super::std_release::capture;
    const MANIFEST: &str = r#"pkg_v1.Package(
    name: "local/hosted_open_place",
    version: "1.0.0",
    min_hirsel: "0.6.0",
    charge: ChargeV1,
    sources: [("main.hirsel", "main")],
    dependencies: [
        ("std", Toolchain(package: "std", major: 1, authority: [])),
        ("store", Toolchain(package: "store", major: 1, authority: [])),
        ("runner", Toolchain(package: "runner", major: 1, authority: [])),
    ],
    build: Some(Build(root_limit: Some(536870912))),
    program: Some(Program(grants: Some([Dir("."), Clock, Random, Tasks]))),
)
"#;
    const SOURCE: &str = r#"fn register(mut _registry: runner.Registry[(), ()]) -> Result[(), runner.RegisterError] {
    Ok(())
}

fn schema(mut _declaration: store.Declare) -> Result[(), store.Error] {
    Ok(())
}

fn startup() -> FrozenBytes {
    runner.freeze_startup(Fixed(runner.empty_startup(1048576u64, 2u64, Some(8388608u64))))
}

fn provide(
    plan: runner.Closed,
    take unit: (),
) -> Result[runner.StartupLive[(), (), (), ()], Exit] {
    runner.empty_live(plan, take unit)
}

fn place_base(dir: Dir, clock: Clock, random: Random, tasks: Tasks, args: Args) -> Result[
    runner.HostedBase[(), ()], Exit] {
    Ok(runner.HostedBase(directory: dir, sizes: store.default_settings(),
        selection: runner.launch_selection(args)?, place: code.describe(register),
        schema: code.describe(schema),
        session: runner.wire_defaults(65536u64, std.http_origin.native_origin()),
        proxies: list.new(), tasks: tasks, clock: clock, random: random,
        stop: runner.Stop(lag_ms: 0u64, grace_ms: 1000u64), idle: None))
}

pub fn main(dir: Dir, clock: Clock, random: Random, tasks: Tasks, args: Args) -> Result[(),
    Exit] waits {
    let Some(_) = runner.launch_factory(clock, code.describe(register), code.describe(schema),
        code.describe(startup), code.describe(serve))? else {
        return Ok(())
    }
    runner.store_hosted(place_base(dir, clock, random, tasks, args)?, args, code.describe(startup))
}

fn serve(dir: Dir, clock: Clock, random: Random, tasks: Tasks, args: Args, entry: places.ServingEntry) -> Result[(),
    Exit] waits {
    runner.serve_checked(entry, args, place_base(dir, clock, random, tasks, args)?,
        code.describe(startup), code.describe(provide), (), None)
}
"#;
    let cache = std::env::var_os("XDG_CACHE_HOME").expect("test cache");
    std::fs::create_dir_all(&cache).unwrap();
    let dir = tempfile::tempdir_in(cache).unwrap();
    let compiler_bin = copy_installed_compiler(dir.path().join("install"));
    let compiler = hirsel_compiler_id::IDENTITY;
    let installed = crate::installation::Installed::discover(&compiler_bin)
        .unwrap()
        .expect("installed toolchain");
    let std_library = installed
        .product(compiler, "std")
        .unwrap()
        .expect("installed std product")
        .store_root();

    let sources = dir.path().join("place");
    std::fs::create_dir_all(&sources).unwrap();
    std::fs::write(sources.join("hirsel.hcfg"), MANIFEST).unwrap();
    std::fs::write(sources.join("main.hirsel"), SOURCE).unwrap();

    let code_dir = dir.path().join("code");
    let metrics = dir.path().join("recipe-metrics.json");
    let build = Command::new(&compiler_bin)
        .arg("build")
        .arg(&sources)
        .arg("--store")
        .arg(dir.path().join("compiler-store"))
        .args([
            "--backend",
            "llvm",
            "--emit",
            "recipe",
            "--set",
            "place.n_place=16777216",
        ])
        .arg("--code-store")
        .arg(&code_dir)
        .arg("--metrics")
        .arg(&metrics)
        .env("XDG_CACHE_HOME", dir.path().join("cache"))
        .env("XDG_DATA_HOME", dir.path().join("data"))
        .env("HIRSEL_MEMORY_LIMIT", "2G")
        .env("HIRSEL_JOBS", "2")
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "emit recipe failed ({}): {}\nmetrics: {:?}",
        build.status,
        String::from_utf8_lossy(&build.stderr),
        std::fs::read_to_string(metrics)
    );
    let target = crate::host::HOST_TARGET.triple().to_owned();
    let root =
        hirsel_code_admission::parse_root(std::str::from_utf8(&build.stdout).unwrap().trim())
            .unwrap();
    let code = hirsel_code_admission::code_store::CodeStore::new(&code_dir);
    let limits = crate::code_admission::limits::local_admission_limits();

    let mut options = NativeOptions::development(
        compiler,
        target,
        PathBuf::new(),
        Link::Driver(PathBuf::new()),
        dir.path().join("place-cold.mod"),
        dir.path().join("cas"),
    );
    options.backend = Backend::Llvm;
    options.codegen = hirsel_core_ids::CodegenProfile::Speed;

    let peak = super::release::PARTITION_PEAK;
    super::release::RELEASE_PARTITION.set(Some(512));
    super::release::RELEASE_JOBS.set(Some(8));
    super::release::RELEASE_BUDGET.set(Some(2 * peak + peak / 2));
    super::release::RELEASE_LOWERED.set(0);
    super::release::RELEASE_PEAK.set(0);

    let assemble = |options| {
        hirsel_core_driver::testing::assembly_memory::collect(|| {
            let verified = crate::code_admission::admit_local_installed(
                compiler,
                &code,
                root,
                &limits,
                &crate::code_admission::NativeSemantics,
                &installed,
            )
            .unwrap();
            assemble_place_image(verified, options, &std_library).unwrap()
        })
    };
    eprintln!("tenant recipe {root}: assembling cold module");
    let ((cold, cold_samples), cold_std) = capture(|| assemble(&options));
    let cold_lowered = super::release::RELEASE_LOWERED.get();
    let cold_peak = super::release::RELEASE_PEAK.get();

    let warm_options = configured(options.clone(), |configured_options| {
        configured_options.output = dir.path().join("place-warm.mod");
    });
    super::release::RELEASE_LOWERED.set(0);
    eprintln!("tenant cold assembly: {cold_lowered} partitions, peak {cold_peak}");
    let ((warm, warm_samples), warm_std) = capture(|| assemble(&warm_options));
    let warm_lowered = super::release::RELEASE_LOWERED.get();
    eprintln!("tenant warm assembly: {warm_lowered} partitions");

    for samples in [&cold_samples, &warm_samples] {
        assert_eq!(samples.first().unwrap().phase, "admission", "{samples:?}");
        assert_eq!(samples.last().unwrap().phase, "hand-off", "{samples:?}");
        assert!(samples.iter().any(|sample| sample.phase == "link"));
        for sample in samples {
            assert_eq!(sample.pid, std::process::id());
            use hirsel_core_layout::Os;
            match crate::host::HOST_TARGET.os() {
                Os::Linux => {
                    assert!(sample.vm_data_bytes.unwrap() > 0, "{sample:?}");
                    assert!(sample.pss_anon_bytes.unwrap() > 0, "{sample:?}");
                    assert!(sample.pss_file_bytes.unwrap() > 0, "{sample:?}");
                }
                Os::Macos | Os::Ios => {
                    assert_eq!(sample.pss_anon_bytes, None);
                    assert_eq!(sample.pss_file_bytes, None);
                }
            }
            match sample.phase {
                "admission" => {
                    assert_eq!(sample.active_partitions, 0);
                    assert!(sample.decoded_body_bytes_retained > 0, "{sample:?}");
                }
                "lowering" => {
                    assert!((1..=2).contains(&sample.active_partitions), "{sample:?}");
                    assert!(sample.decoded_body_bytes_retained > 0, "{sample:?}");
                }
                "link" | "hand-off" => {
                    assert_eq!(sample.active_partitions, 0);
                    assert_eq!(sample.decoded_body_bytes_retained, 0);
                }
                phase => panic!("unexpected assembly phase {phase}"),
            }
        }
    }
    assert!(cold_samples.iter().any(|sample| sample.phase == "lowering"));
    assert!(warm_samples.iter().all(|sample| sample.phase != "lowering"));

    super::release::RELEASE_JOBS.set(None);
    super::release::RELEASE_BUDGET.set(None);
    super::release::RELEASE_PARTITION.set(None);

    assert!(
        cold_lowered > 1,
        "expected partitioned LLVM lowering, lowered only {cold_lowered} partitions"
    );
    assert!(
        cold_peak <= 2,
        "PARTITION_PEAK budget for 2 workers lowered {cold_peak} partitions at once"
    );
    assert_eq!(
        cold.reach.std_lowered, 0,
        "packed Place LLVM build must reuse prebuilt std_side"
    );
    assert!(cold.compiled > 0, "cold build must emit release parts");
    assert_eq!(warm_lowered, 0, "warm build must lower 0 partitions");
    assert_eq!(warm.compiled, 0, "warm build must compile 0 parts");
    assert_eq!(warm.reach.std_lowered, 0);
    assert!(
        !cold_std.parts.is_empty(),
        "the module reaches installed std parts"
    );
    assert_eq!(
        warm_std.parts, cold_std.parts,
        "the same ordered object and debug bytes"
    );

    let cold_bytes = std::fs::read(&cold.executable).unwrap();
    let warm_bytes = std::fs::read(&warm.executable).unwrap();
    assert_eq!(cold_bytes, warm_bytes, "warm module matches cold bytes");

    let parsed = hirsel_mod::Module::parse(&cold_bytes).unwrap();
    assert_eq!(parsed.header.backend, hirsel_mod::Backend::Llvm);
    super::placement::check_serving_pack7(&parsed).unwrap();
    assert!(
        parsed
            .entries()
            .any(|e| e.role == hirsel_mod::EntryRole::Activation),
        "module has Activation entry"
    );
    assert!(
        parsed
            .entries()
            .any(|e| e.role == hirsel_mod::EntryRole::ServingFactory),
        "module has ServingFactory entry"
    );
}
