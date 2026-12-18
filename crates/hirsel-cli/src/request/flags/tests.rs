use super::*;

#[test]
fn build_root_budget_refusal_has_a_checked_manifest_edit() {
    use hirsel_envelope::{Applicability, BudgetAmount, RepairFact};
    hirsel_core_eval::validate::install();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(hirsel_pkg::package_dir::MANIFEST);
    let source = r#"pkg_v1.Package(
    name: "local/test",
    version: "1.0.0",
    min_hirsel: "0.4.4",
    charge: ChargeV1,
    sources: [("main.hirsel", "main")],
    dependencies: [],
    build: Some(Build(root_limit: Some(33554432))),
    place: Some(Place(n_place: Some(67108864))),
)
"#;
    std::fs::write(&path, source).unwrap();
    let failure = place_root(
        "build",
        true,
        Some(33554432),
        Some(67108864),
        Some(directory.path()),
    )
    .unwrap_err();
    let diagnostic = &failure.diagnostics[0];
    assert_eq!(
        diagnostic.repair,
        Some(RepairFact::BudgetExceeded {
            knob: Some("build.root_limit".into()),
            amount: Some(BudgetAmount::Number(67108864)),
            limit: 33554432,
            unit: "bytes".into(),
        })
    );
    let [fix] = diagnostic.fixes.as_slice() else {
        panic!("{diagnostic:?}")
    };
    assert_eq!(fix.applicability, Applicability::Maybe);
    let [edit] = fix.edits.as_slice() else {
        panic!("{fix:?}")
    };
    assert_eq!(edit.module, path.display().to_string());
    assert_eq!(edit.old, "33554432");
    assert_eq!(edit.text, "67108864");
    assert_eq!((edit.line, edit.column), (Some(8), Some(40)));
    let resolved =
        hirsel_core_driver::diagnostics::apply::resolve(fix, |_| Ok(((), source.as_bytes())))
            .unwrap();
    let repaired =
        hirsel_core_driver::diagnostics::apply::splice(source.as_bytes(), &resolved[&()]);
    use hirsel_config_schema::{Config, Limits, pkg_v1};
    let package = pkg_v1::Package::read(&repaired, Limits::default()).unwrap();
    assert!(
        place_root(
            "build",
            true,
            package.build.unwrap().root_limit,
            package.place.unwrap().n_place,
            Some(directory.path())
        )
        .is_ok()
    );
}

#[test]
fn build_preserves_an_explicit_default_stack_reserve() {
    use crate::launch_settings::{PLACE_TIMEOUT, STACK_RESERVE};

    let bytes = STACK_RESERVE.default.unwrap();
    let stack = Opt::Setting(format!("{}={bytes}", STACK_RESERVE.key));
    let timeout = Opt::Setting(format!("{}=7500", PLACE_TIMEOUT.key));
    let flags = CompilerFlags::read(vec![stack.clone(), timeout], "build").unwrap();
    assert_eq!(flags.stack_reserve, Some(bytes));
    assert_eq!(flags.place_timeout, Duration::from_millis(7500));
    assert_eq!(
        CompilerFlags::read(vec![], "build").unwrap().stack_reserve,
        None
    );

    let error = CompilerFlags::read(vec![stack, Opt::Setting("cli.timeout=10".into())], "build")
        .err()
        .unwrap();
    assert_eq!(
        error.to_string(),
        "unknown setting for this command: cli.timeout"
    );
}

#[test]
fn test_timeout_is_accepted_with_eval_and_mixed_backends() {
    for backend in ["eval", "eval,cranelift", "cranelift,eval"] {
        let flags = CompilerFlags::read(
            vec![
                Opt::TestBackend(backend.into()),
                Opt::TestTimeout("300".into()),
            ],
            "test",
        )
        .unwrap_or_else(|e| panic!("backend {backend} rejected --test-timeout: {e}"));
        assert_eq!(flags.test_timeout, Some(Duration::from_secs(300)));
    }
    let err = CompilerFlags::read(vec![Opt::TestBackend("eval".into()), Opt::Sim], "test")
        .err()
        .expect("eval must still refuse --sim");
    assert!(err.to_string().contains("--sim"), "{err}");
}

#[test]
fn consumer_cross_install_flags_require_valid_product_modes() {
    let flags = CompilerFlags::read(
        vec![
            Opt::Install("/tmp/prefix".into()),
            Opt::ConsumerCompiler("/tmp/hirsel-arm64".into()),
            Opt::ConsumerLlvm("/tmp/libLLVM.so.23.1".into()),
        ],
        "std-product",
    )
    .expect("cross-install flags must be accepted with --install");
    assert_eq!(
        flags.consumer_compiler,
        Some(PathBuf::from("/tmp/hirsel-arm64"))
    );
    assert_eq!(
        flags.consumer_llvm,
        Some(PathBuf::from("/tmp/libLLVM.so.23.1"))
    );

    let prebuild = CompilerFlags::read(
        vec![
            Opt::Store("/tmp/store".into()),
            Opt::Target("aarch64-unknown-linux-gnu".into()),
            Opt::ConsumerLlvm("/tmp/libLLVM.so.23.1".into()),
        ],
        "std-product",
    )
    .expect("--consumer-llvm must remain accepted for --store --target prebuild");
    assert_eq!(
        prebuild.consumer_llvm,
        Some(PathBuf::from("/tmp/libLLVM.so.23.1"))
    );

    let err = CompilerFlags::read(
        vec![Opt::ConsumerCompiler("/tmp/hirsel-arm64".into())],
        "core-product",
    )
    .err()
    .expect("--consumer-compiler without --install must be refused");
    assert!(err.to_string().contains("--consumer-compiler"), "{err}");

    let err = CompilerFlags::read(
        vec![
            Opt::Install("/tmp/prefix".into()),
            Opt::Store("/tmp/store".into()),
            Opt::ConsumerLlvm("/tmp/libLLVM.so.23.1".into()),
        ],
        "std-product",
    )
    .err()
    .expect("--consumer-llvm with both --install and --store must be refused");
    assert!(err.to_string().contains("--consumer-llvm"), "{err}");
}

#[test]
fn compiler_grant_requires_operator_settings_and_obeys_the_host() {
    hirsel_core_eval::validate::install();
    let file = tempfile::NamedTempFile::new().unwrap();
    let path = Opt::SettingsFile(file.path().to_str().unwrap().into());
    let key = "host.registry.check.wall_ms";
    let override_wall = Opt::Setting(format!("{key}=100"));
    for (cpu, wall, memory) in [(4, 4000, 256 << 20), (40, 60000, 640 << 20)] {
        std::fs::write(file.path(), format!("registry.Settings(host: Host(registry: Some(Registry(check: Some(Check(cpu_seconds: Some({cpu}), wall_ms: Some({wall}), memory_bytes: Some({memory})))))))")).unwrap();
        let flags = CompilerFlags::read(vec![path.clone()], "run").unwrap();
        assert_eq!(
            flags.compiler_args,
            [format!(
                "--hirsel-compiler-settings={}",
                file.path().canonicalize().unwrap().display()
            )]
        );
        let error = CompilerFlags::read(vec![path.clone(), override_wall.clone()], "run")
            .err()
            .unwrap();
        assert!(error.to_string().contains(key), "{error}");
        let mut args = Vec::new();
        assert!(
            run_grants("run", &Default::default(), flags.compiler_args, &mut args)
                .unwrap_err()
                .contains("Compiler grant")
        );
        assert!(args.is_empty());
    }
    for injected in [
        "--hirsel-compiler-set=host.registry.check.memory_bytes=4294967296",
        "--hirsel-compiler-settings=/tmp/other",
    ] {
        let mut args = vec![injected.to_owned()];
        assert!(run_grants("run", &Default::default(), Vec::new(), &mut args).is_err());
        let mut literal = vec!["--label".to_owned(), injected.to_owned()];
        run_grants("run", &Default::default(), Vec::new(), &mut literal).unwrap();
        assert_eq!(literal, ["--label", injected]);
    }
    let too_large = Opt::Setting("host.registry.check.memory_bytes=18446744073709551615".into());
    assert!(
        CompilerFlags::read(vec![too_large], "run")
            .err()
            .unwrap()
            .to_string()
            .contains("memory_bytes")
    );
}

mod simulation {
    use super::Opt;
    use super::sim::*;
    use hirsel_core_ids::sim_token::{SimRunConfig, SimScheduleToken};

    fn config(flags: &SimCliFlags) -> SimRunConfig {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sim.a");
        std::fs::write(&path, b"archive:hirsel_core_sim_world_runtime!").unwrap();
        let (config, replace) =
            resolve_sim_world(flags, &Default::default(), true, true, &mut Some(path)).unwrap();
        assert!(!replace);
        config.unwrap()
    }

    #[test]
    fn sim_starvation_requires_world_and_mixed_replay_is_refused() {
        let mut flags = SimCliFlags::default();
        flags.handle(Opt::SimFailOnStarvation).unwrap();
        assert!(flags.validate(false, &mut None, None, None).is_err());
        assert!(flags.validate(true, &mut None, None, None).unwrap());
        let strict = config(&flags);
        assert_ne!(
            strict.cache_key_tuple(),
            config(&SimCliFlags::default()).cache_key_tuple()
        );
        let token = SimScheduleToken {
            root_seed: 7,
            build_digest_short: "1234567890abcdef".to_owned(),
            skew_mode: "off".into(),
            payload: Default::default(),
        };
        flags.handle(Opt::SimReplay(token.encode())).unwrap();
        flags.handle(Opt::AllowHostGrants).unwrap();
        assert!(
            flags
                .validate(true, &mut None, None, None)
                .unwrap_err()
                .contains("--allow-host-grants conflicts with --sim-replay")
        );
    }

    #[test]
    fn sim_replay_supplies_seed_and_default_skew_without_overriding_explicit_skew() {
        let mut flags = SimCliFlags::default();
        let token = SimScheduleToken {
            root_seed: u64::MAX,
            build_digest_short: "1234567890abcdef".to_owned(),
            skew_mode: "bounded".into(),
            payload: Default::default(),
        };
        flags.handle(Opt::SimReplay(token.encode())).unwrap();
        flags.handle(Opt::AllowBuildDrift).unwrap();
        let mut seed = None;
        assert!(flags.validate(false, &mut seed, None, None).unwrap());
        assert_eq!(seed, Some(u64::MAX));
        let replay = config(&flags);
        assert!(replay.sim_world && replay.minimize && replay.allow_build_drift);
        assert_eq!(replay.skew.as_deref(), Some("bounded"));
        flags.handle(Opt::SimSkew("off".into())).unwrap();
        flags.handle(Opt::SimStrategy("pct4".into())).unwrap();
        flags.handle(Opt::NoSimMinimize).unwrap();
        let explicit = config(&flags);
        assert_eq!(explicit.skew.as_deref(), Some("off"));
        assert_eq!(explicit.strategy.as_deref(), Some("pct4"));
        assert!(!explicit.minimize);
        for (mut seed, seeds, base) in [
            (Some(0), None, None),
            (None, Some(1), None),
            (None, None, Some(0)),
        ] {
            let before = seed;
            assert!(
                flags
                    .validate(true, &mut seed, seeds, base)
                    .unwrap_err()
                    .starts_with("--sim-replay supplies its own seed")
            );
            assert_eq!(seed, before);
        }
    }

    #[test]
    fn sim_refuses_invalid_settings_at_the_option_and_preserves_prior_values() {
        let mut flags = SimCliFlags::default();
        flags.handle(Opt::SimSkew("bounded".into())).unwrap();
        assert_eq!(
            flags.handle(Opt::SimSkew("ά".into())).unwrap_err(),
            "--sim-skew expects off, bounded, or adversarial (got `ά`)"
        );
        assert!(
            flags
                .handle(Opt::SimStrategy("pct0".into()))
                .unwrap_err()
                .starts_with("--sim-strategy expects")
        );
        flags.handle(Opt::SimMinimize).unwrap();
        flags.handle(Opt::SimMinimize).unwrap();
        assert_eq!(
            flags.handle(Opt::NoSimMinimize).unwrap_err(),
            "choose one of --sim-minimize and --no-sim-minimize"
        );
        assert!(flags.handle(Opt::SimReplay("invalid".into())).is_err());
        assert_eq!(config(&flags).skew.as_deref(), Some("bounded"));
    }

    #[test]
    fn sim_runtime_requires_a_marker_for_explicit_archives_and_respects_providers() {
        let flags = SimCliFlags::default();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("plain.a");
        std::fs::write(&path, b"normal runtime").unwrap();
        let mut runtime = Some(path.clone());
        let mut providers = hirsel_pkg::grant::SimProviders::default();
        assert_eq!(
            resolve_sim_world(&flags, &providers, true, true, &mut runtime).unwrap(),
            (None, false)
        );
        providers.fs = Some(hirsel_pkg::grant::SimFs);
        assert!(
            resolve_sim_world(&flags, &providers, true, true, &mut runtime)
                .unwrap_err()
                .contains("require a sim-world runtime archive")
        );
        assert!(
            resolve_sim_world(&flags, &providers, false, true, &mut runtime)
                .unwrap_err()
                .starts_with("cross-Unit")
        );
        assert_eq!(runtime, Some(path));
    }
}

#[test]
fn test_command_admits_and_validates_host_registry_check_settings() {
    let flags = CompilerFlags::read(
        vec![
            Opt::Setting("host.registry.check.cpu_seconds=20".into()),
            Opt::Setting("host.registry.check.wall_ms=20000".into()),
            Opt::Setting("host.registry.check.memory_bytes=536870912".into()),
            Opt::Setting("host.registry.check.raw_bytes=8192".into()),
            Opt::Setting("host.compiler.workers=1".into()),
            Opt::Setting("host.compiler.queue=4".into()),
        ],
        "test",
    )
    .expect("test must accept valid host.registry.check.* and host.compiler.* settings");
    assert_eq!(
        flags.compiler_args,
        vec![
            "--hirsel-compiler-set=host.registry.check.cpu_seconds=20",
            "--hirsel-compiler-set=host.registry.check.wall_ms=20000",
            "--hirsel-compiler-set=host.registry.check.memory_bytes=536870912",
            "--hirsel-compiler-set=host.registry.check.raw_bytes=8192",
            "--hirsel-compiler-set=host.compiler.workers=1",
            "--hirsel-compiler-set=host.compiler.queue=4",
        ]
    );

    for invalid in [
        "host.registry.check.cpu_seconds=0",
        "host.registry.check.wall_ms=0",
        "host.registry.check.memory_bytes=0",
        "host.registry.check.cpu_seconds=abc",
        "host.registry.check.wall_ms",
        "host.registry.check.unknown_field=1",
    ] {
        assert!(
            CompilerFlags::read(vec![Opt::Setting(invalid.into())], "test").is_err(),
            "test must refuse invalid compiler setting {invalid:?}"
        );
    }

    assert!(
        CompilerFlags::read(
            vec![
                Opt::Setting("host.registry.check.cpu_seconds=10".into()),
                Opt::Setting("host.registry.check.cpu_seconds=20".into()),
            ],
            "test",
        )
        .is_err(),
        "test must refuse repeated host.registry.check.* settings"
    );

    for other_command in ["check", "build"] {
        assert!(
            CompilerFlags::read(
                vec![Opt::Setting("host.registry.check.cpu_seconds=20".into())],
                other_command,
            )
            .is_err(),
            "{other_command} must still refuse host.registry.check.* settings"
        );
    }
}
